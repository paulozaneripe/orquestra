//! Repositórios em memória, só para testes (o histórico de conversas usa SQLite em memória, não uma cópia daqui).
use std::collections::HashMap;
use std::sync::RwLock;

use crate::application::ports::{AgentRepository, SecretStore, StoredAgents};

/// Agentes em memória, para testes.
#[derive(Default)]
pub struct InMemoryAgentRepository(std::sync::Mutex<StoredAgents>);

impl AgentRepository for InMemoryAgentRepository {
    fn load(&self) -> StoredAgents {
        self.0.lock().unwrap().clone()
    }

    fn save(&self, agents: &StoredAgents) -> Result<(), String> {
        *self.0.lock().unwrap() = agents.clone();
        Ok(())
    }
}

/// Cofre em memória, para testes.
#[derive(Default)]
pub struct InMemorySecretStore(RwLock<HashMap<String, String>>);

impl SecretStore for InMemorySecretStore {
    fn set(&self, name: &str, secret: &str) -> Result<(), String> {
        self.0.write().unwrap().insert(name.into(), secret.into());
        Ok(())
    }

    fn get(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.read().unwrap().get(name).cloned())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.0.write().unwrap().remove(name);
        Ok(())
    }
}

/// AGENTS.md em memória, para testes.
#[derive(Default)]
pub struct InMemoryAgentsMdRepository(std::sync::Mutex<crate::domain::agents_md::AgentsMdSettings>);

impl crate::application::ports::AgentsMdRepository for InMemoryAgentsMdRepository {
    fn load(&self) -> crate::domain::agents_md::AgentsMdSettings {
        self.0.lock().unwrap().clone()
    }

    fn save(&self, settings: &crate::domain::agents_md::AgentsMdSettings) -> Result<(), String> {
        *self.0.lock().unwrap() = settings.clone();
        Ok(())
    }
}
