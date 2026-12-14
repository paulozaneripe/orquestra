//! AGENTS.md global e escolhas por provedor em `agents-md.json` na pasta de dados do app.
use std::path::PathBuf;

use super::json_document::JsonDocument;
use crate::application::ports::AgentsMdRepository;
use crate::domain::agents_md::AgentsMdSettings;

pub struct JsonAgentsMdRepository(JsonDocument);

impl JsonAgentsMdRepository {
    pub fn new(data_dir: PathBuf) -> Self {
        Self(JsonDocument::new(data_dir, "agents-md.json"))
    }
}

impl AgentsMdRepository for JsonAgentsMdRepository {
    fn load(&self) -> AgentsMdSettings {
        self.0.load()
    }

    fn save(&self, settings: &AgentsMdSettings) -> Result<(), String> {
        self.0.save(settings)
    }
}
