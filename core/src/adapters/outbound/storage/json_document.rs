//! Documento JSON na pasta de dados do app: leitura tolerante e gravação atômica.
use std::fs;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::domain::locale::{locale, tr, Locale};

pub struct JsonDocument {
    path: PathBuf,
}

impl JsonDocument {
    pub fn new(data_dir: PathBuf, file_name: &str) -> Self {
        Self { path: data_dir.join(file_name) }
    }

    /// Arquivo ausente vira o valor padrão; arquivo ilegível é preservado como `.invalido` para diagnóstico.
    pub fn load<T: DeserializeOwned + Default>(&self) -> T {
        let Ok(content) = fs::read_to_string(&self.path) else { return T::default() };
        match serde_json::from_str(&content) {
            Ok(value) => value,
            Err(error) => {
                let backup = self.path.with_extension("json.invalido");
                let _ = fs::rename(&self.path, &backup);
                eprintln!("[orquestra-core] {} inválido ({error}); movido para {}", self.path.display(), backup.display());
                T::default()
            }
        }
    }

    /// Grava em arquivo temporário e renomeia: uma falha no meio nunca deixa o JSON pela metade.
    pub fn save<T: Serialize>(&self, value: &T) -> Result<(), String> {
        let directory = self.path.parent().ok_or(tr("pasta de dados inválida", "invalid data folder"))?;
        fs::create_dir_all(directory).map_err(|e| match locale() {
            Locale::PtBr => format!("não foi possível criar {}: {e}", directory.display()),
            Locale::En => format!("could not create {}: {e}", directory.display()),
        })?;
        let content = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        let temporary = self.path.with_extension("json.tmp");
        fs::write(&temporary, content).map_err(|e| write_error(&temporary, e))?;
        fs::rename(&temporary, &self.path).map_err(|e| write_error(&self.path, e))
    }
}

fn write_error(path: &std::path::Path, error: std::io::Error) -> String {
    match locale() {
        Locale::PtBr => format!("não foi possível gravar {}: {error}", path.display()),
        Locale::En => format!("could not write {}: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq, Serialize, serde::Deserialize)]
    struct Sample {
        values: Vec<String>,
    }

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("orquestra-json-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn round_trips_and_starts_empty() {
        let dir = temp_dir();
        let document = JsonDocument::new(dir.clone(), "sample.json");
        assert_eq!(document.load::<Sample>(), Sample::default());

        let sample = Sample { values: vec!["a".into()] };
        document.save(&sample).unwrap();
        assert_eq!(document.load::<Sample>(), sample);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_file_is_kept_as_backup() {
        let dir = temp_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sample.json"), "{ quebrado").unwrap();
        assert_eq!(JsonDocument::new(dir.clone(), "sample.json").load::<Sample>(), Sample::default());
        assert!(dir.join("sample.json.invalido").is_file());
        let _ = fs::remove_dir_all(dir);
    }
}
