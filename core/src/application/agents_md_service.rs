//! Caso de uso do AGENTS.md: texto global, escolha por provedor e o texto que cada provedor recebe.
use std::sync::{Arc, RwLock};

use serde::Serialize;

use crate::application::catalog_service::CatalogService;
use crate::application::error::AppError;
use crate::application::ports::AgentsMdRepository;
use crate::domain::agents_md::{normalize_agents_md, AgentsMdSettings, AgentsMdSource, ProviderAgentsMd, MAX_AGENTS_MD_CHARS};
use crate::domain::locale::tr;

/// O que a interface recebe: as escolhas gravadas e o limite de tamanho (o núcleo é a fonte da regra).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsMdView {
    #[serde(flatten)]
    pub settings: AgentsMdSettings,
    pub max_chars: usize,
}

pub struct AgentsMdService {
    catalog: Arc<CatalogService>,
    repository: Arc<dyn AgentsMdRepository>,
    settings: RwLock<AgentsMdSettings>,
}

impl AgentsMdService {
    pub fn new(catalog: Arc<CatalogService>, repository: Arc<dyn AgentsMdRepository>) -> Self {
        let settings = RwLock::new(repository.load());
        Self { catalog, repository, settings }
    }

    pub fn view(&self) -> AgentsMdView {
        AgentsMdView { settings: self.settings.read().unwrap().clone(), max_chars: MAX_AGENTS_MD_CHARS }
    }

    /// Texto que as conversas com este provedor recebem no prompt de sistema.
    pub fn for_provider(&self, provider_id: &str) -> String {
        self.settings.read().unwrap().effective_for(provider_id).to_string()
    }

    pub fn set_global(&self, content: &str) -> Result<AgentsMdView, AppError> {
        let content = normalize_agents_md(content).map_err(AppError::RuleViolated)?;
        self.update(|settings| settings.global = content)
    }

    /// Escolhe a origem do provedor e grava o texto específico (mantido mesmo quando volta para o global).
    pub fn set_provider(&self, provider_id: &str, source: AgentsMdSource, content: &str) -> Result<AgentsMdView, AppError> {
        if self.catalog.find_provider(provider_id).is_none() {
            return Err(AppError::NotFound(format!("{} '{provider_id}'", tr("provedor", "provider"))));
        }
        let content = normalize_agents_md(content).map_err(AppError::RuleViolated)?;
        self.update(|settings| {
            settings.providers.insert(provider_id.to_string(), ProviderAgentsMd { source, content });
        })
    }

    /// Grava primeiro e só então troca o estado em memória: uma falha de disco não deixa os dois diferentes.
    fn update(&self, change: impl FnOnce(&mut AgentsMdSettings)) -> Result<AgentsMdView, AppError> {
        let mut next = self.settings.read().unwrap().clone();
        change(&mut next);
        self.repository.save(&next).map_err(AppError::Internal)?;
        *self.settings.write().unwrap() = next;
        Ok(self.view())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::providers::all_providers;
    use crate::adapters::outbound::storage::memory::InMemoryAgentsMdRepository;

    fn service_with(repository: Arc<InMemoryAgentsMdRepository>) -> AgentsMdService {
        let catalog = Arc::new(CatalogService::new(all_providers(&std::env::temp_dir().join("orquestra-testes"), true)));
        AgentsMdService::new(catalog, repository)
    }

    #[test]
    fn providers_use_the_global_text_until_they_choose_their_own() {
        let repository = Arc::new(InMemoryAgentsMdRepository::default());
        let service = service_with(repository.clone());
        service.set_global("Responda em português.\r\n").unwrap();
        assert_eq!(service.for_provider("anthropic"), "Responda em português.");

        service.set_provider("openai", AgentsMdSource::Custom, "Use exemplos em TypeScript.").unwrap();
        assert_eq!(service.for_provider("openai"), "Use exemplos em TypeScript.");
        assert_eq!(service.for_provider("anthropic"), "Responda em português.");

        service.set_provider("openai", AgentsMdSource::Global, "Use exemplos em TypeScript.").unwrap();
        assert_eq!(service.for_provider("openai"), "Responda em português.");
        let reloaded = service_with(repository);
        assert_eq!(reloaded.view().settings.providers["openai"].content, "Use exemplos em TypeScript.", "texto específico guardado");
    }

    #[test]
    fn rejects_unknown_providers_and_oversized_texts() {
        let service = service_with(Arc::new(InMemoryAgentsMdRepository::default()));
        assert!(service.set_provider("inexistente", AgentsMdSource::Custom, "x").is_err());
        assert!(service.set_global(&"a".repeat(MAX_AGENTS_MD_CHARS + 1)).is_err());
        assert_eq!(service.view().settings.global, "", "nada gravado após a recusa");
    }
}
