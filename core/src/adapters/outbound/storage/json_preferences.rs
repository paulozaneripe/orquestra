//! Preferências do app (o idioma) em `preferences.json` na pasta de dados do app.
use std::path::PathBuf;

use super::json_document::JsonDocument;
use crate::application::ports::{PreferencesRepository, StoredPreferences};

pub struct JsonPreferencesRepository(JsonDocument);

impl JsonPreferencesRepository {
    pub fn new(data_dir: PathBuf) -> Self {
        Self(JsonDocument::new(data_dir, "preferences.json"))
    }
}

impl PreferencesRepository for JsonPreferencesRepository {
    fn load(&self) -> StoredPreferences {
        self.0.load()
    }

    fn save(&self, preferences: &StoredPreferences) -> Result<(), String> {
        self.0.save(preferences)
    }
}
