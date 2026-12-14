//! Preferências do app guardadas pelo núcleo: o idioma. Ao abrir e a cada troca, o idioma efetivo passa a valer para tudo
//! o que o núcleo gera (erros, mensagens, prompts e descrições das ferramentas).
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::application::error::AppError;
use crate::application::ports::{PreferencesRepository, StoredPreferences};
use crate::domain::locale::{set_locale, tr, LanguagePreference, Locale};

/// O que a interface recebe: a escolha, o idioma efetivo e o do sistema (para o rótulo "Seguir o Windows").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesView {
    pub language: LanguagePreference,
    pub locale: Locale,
    pub system_locale: Locale,
}

pub struct PreferencesService {
    repository: Arc<dyn PreferencesRepository>,
    system_locale: Locale,
    language: Mutex<LanguagePreference>,
}

impl PreferencesService {
    pub fn new(repository: Arc<dyn PreferencesRepository>, system_locale: Locale) -> Self {
        let language = repository.load().language;
        set_locale(language.resolve(system_locale));
        Self { repository, system_locale, language: Mutex::new(language) }
    }

    pub fn view(&self) -> PreferencesView {
        let language = *self.language.lock().unwrap();
        PreferencesView { language, locale: language.resolve(self.system_locale), system_locale: self.system_locale }
    }

    pub fn set_language(&self, language: LanguagePreference) -> Result<PreferencesView, AppError> {
        let mut current = self.language.lock().unwrap();
        self.repository.save(&StoredPreferences { language }).map_err(|error| {
            AppError::Internal(format!("{}: {error}", tr("não foi possível gravar o idioma", "could not save the language")))
        })?;
        *current = language;
        set_locale(language.resolve(self.system_locale));
        drop(current);
        Ok(self.view())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct InMemoryPreferences(Mutex<StoredPreferences>);

    impl PreferencesRepository for InMemoryPreferences {
        fn load(&self) -> StoredPreferences {
            self.0.lock().unwrap().clone()
        }

        fn save(&self, preferences: &StoredPreferences) -> Result<(), String> {
            *self.0.lock().unwrap() = preferences.clone();
            Ok(())
        }
    }

    #[test]
    fn follows_the_system_until_the_user_picks_a_language_and_remembers_it() {
        let repository = Arc::new(InMemoryPreferences::default());
        let service = PreferencesService::new(repository.clone(), Locale::En);
        assert_eq!(service.view(), PreferencesView { language: LanguagePreference::System, locale: Locale::En, system_locale: Locale::En });

        let chosen = service.set_language(LanguagePreference::PtBr).unwrap();
        assert_eq!(chosen.locale, Locale::PtBr);
        assert_eq!(chosen.system_locale, Locale::En);

        let reopened = PreferencesService::new(repository, Locale::En);
        assert_eq!(reopened.view().language, LanguagePreference::PtBr, "a escolha fica gravada");
        // O idioma do processo volta ao padrão dos outros testes.
        set_locale(Locale::PtBr);
    }
}
