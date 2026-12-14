//! Agentes personalizados e ordem da fila em `agents.json` na pasta de dados do app.
use std::path::PathBuf;

use super::json_document::JsonDocument;
use crate::application::ports::{AgentRepository, StoredAgents};

pub struct JsonAgentRepository(JsonDocument);

impl JsonAgentRepository {
    pub fn new(data_dir: PathBuf) -> Self {
        Self(JsonDocument::new(data_dir, "agents.json"))
    }
}

impl AgentRepository for JsonAgentRepository {
    fn load(&self) -> StoredAgents {
        self.0.load()
    }

    fn save(&self, agents: &StoredAgents) -> Result<(), String> {
        self.0.save(agents)
    }
}
