//! Estado da configuração inicial em `setup.json` na pasta de dados do app (sem segredos).
use std::path::PathBuf;

use super::json_document::JsonDocument;
use crate::application::ports::SetupRepository;
use crate::domain::setup::SetupState;

pub struct JsonSetupRepository(JsonDocument);

impl JsonSetupRepository {
    pub fn new(data_dir: PathBuf) -> Self {
        Self(JsonDocument::new(data_dir, "setup.json"))
    }
}

impl SetupRepository for JsonSetupRepository {
    fn load(&self) -> SetupState {
        self.0.load()
    }

    fn save(&self, state: &SetupState) -> Result<(), String> {
        self.0.save(state)
    }
}
