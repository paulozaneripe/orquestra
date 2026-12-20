use std::sync::Arc;

use crate::application::events::CoreEvent;
use crate::application::ports::{EventPublisher, LlmProvider};
use crate::domain::agent::ModelRef;
use crate::domain::effort::EffortScale;
use crate::domain::provider::ProviderInfo;

/// Catálogo de provedores de LLM registrados. Os agentes ficam no AgentService.
pub struct CatalogService {
    providers: Vec<Arc<dyn LlmProvider>>,
    /// Avisa a interface quando credenciais ou modelos mudam.
    events: Option<Arc<dyn EventPublisher>>,
}

impl CatalogService {
    pub fn new(providers: Vec<Arc<dyn LlmProvider>>) -> Self {
        Self { providers, events: None }
    }

    pub fn with_events(mut self, events: Arc<dyn EventPublisher>) -> Self {
        self.events = Some(events);
        self
    }

    /// Provedores com os modelos pequenos e baratos marcados (`ModelInfo::is_small`).
    pub fn list_providers(&self) -> Vec<ProviderInfo> {
        self.providers
            .iter()
            .map(|provider| {
                let mut info = provider.info();
                let small = provider.utility_models();
                for model in &mut info.models {
                    model.is_small = small.contains(&model.id);
                }
                info
            })
            .collect()
    }

    pub fn find_provider(&self, provider_id: &str) -> Option<Arc<dyn LlmProvider>> {
        self.providers.iter().find(|p| p.id() == provider_id).cloned()
    }

    /// Mesmo modelo com o id atual do catálogo (apelidos antigos viram o id real).
    pub fn canonical_ref(&self, model: &ModelRef) -> ModelRef {
        let Some(provider) = self.find_provider(&model.provider_id) else { return model.clone() };
        ModelRef { provider_id: model.provider_id.clone(), model: provider.canonical_model(&model.model).to_string(), effort: model.effort.clone() }
    }

    /// A escala de esforço com os níveis de todos os modelos do catálogo: muda quando uma CLI informa níveis novos.
    pub fn effort_scale(&self) -> EffortScale {
        let mut scale = EffortScale::default();
        for model in self.providers.iter().flat_map(|provider| provider.info().models) {
            scale.learn(&model.effort_levels, &model.effort_descriptions);
        }
        scale
    }

    pub fn has_model(&self, provider_id: &str, model_id: &str) -> bool {
        self.find_provider(provider_id).is_some_and(|p| p.info().models.iter().any(|m| m.id == model_id))
    }

    /// Confere de novo a conta do provedor (CLI instalada e logada) e descobre os modelos dele; a tela recebe catalog.updated.
    pub async fn refresh(&self, provider_id: &str) -> Result<(), String> {
        let Some(provider) = self.find_provider(provider_id) else { return Ok(()) };
        let result = provider.refresh().await;
        self.publish();
        result
    }

    /// Atualiza todos os provedores (na abertura do app). Falhas ficam no log; os modelos padrão continuam valendo.
    pub async fn refresh_all(&self) {
        for provider in &self.providers {
            if let Err(error) = provider.refresh().await {
                eprintln!("[orquestra-core] modelos de '{}' não atualizados: {error}", provider.id());
            }
        }
        self.publish();
    }

    fn publish(&self) {
        if let Some(events) = &self.events {
            events.publish(CoreEvent::CatalogUpdated(self.list_providers()));
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use super::*;
    use crate::application::ports::{CancelSignal, ChatOutcome, ChatRequest, TokenSink};
    use crate::domain::effort::Effort;
    use crate::domain::provider::{ModelInfo, ProviderStatus};

    /// Provedor que só informa os seus modelos.
    struct ListedModels(&'static str, Vec<ModelInfo>);

    #[async_trait]
    impl LlmProvider for ListedModels {
        fn id(&self) -> &str {
            self.0
        }

        fn info(&self) -> ProviderInfo {
            ProviderInfo {
                id: self.0.into(),
                name: self.0.into(),
                vendor: String::new(),
                status: ProviderStatus::Ready,
                status_detail: None,
                account: None,
                requires_account: false,
                models: self.1.clone(),
            }
        }

        async fn stream_chat(&self, _: ChatRequest, _: &dyn TokenSink, _: &CancelSignal) -> Result<ChatOutcome, String> {
            Err("sem respostas".into())
        }

        fn utility_models(&self) -> Vec<String> {
            self.1.iter().filter(|model| model.id.ends_with("-mini")).map(|model| model.id.clone()).collect()
        }
    }

    #[test]
    fn the_list_marks_the_small_cheap_models_of_each_provider() {
        let models = vec![ModelInfo::new("grande", "Grande"), ModelInfo::new("leve-mini", "Leve")];
        let catalog = CatalogService::new(vec![Arc::new(ListedModels("a", models))]);

        let listed = &catalog.list_providers()[0].models;
        let small: Vec<&str> = listed.iter().filter(|model| model.is_small).map(|model| model.id.as_str()).collect();
        assert_eq!(small, ["leve-mini"]);
        assert_eq!(serde_json::to_value(&listed[1]).unwrap()["isSmall"], true, "a tela recebe a marca");
    }

    #[test]
    fn the_effort_scale_gathers_the_levels_of_every_provider() {
        let hyper = Effort::from_key("hyper").unwrap();
        let new_cli = ModelInfo::new("novo", "Novo")
            .with_effort_levels(Effort::list(&["low", "max", "ultra", "hyper"]))
            .with_effort_descriptions(vec![(hyper.clone(), "Beyond ultra".into())]);
        let old_cli = ModelInfo::new("antigo", "Antigo").with_effort_levels(Effort::list(&["low", "medium", "max"]));
        let catalog = CatalogService::new(vec![Arc::new(ListedModels("a", vec![old_cli])), Arc::new(ListedModels("b", vec![new_cli]))]);

        let scale = catalog.effort_scale();
        let json = serde_json::to_value(&scale).unwrap();
        let keys: Vec<&str> = json.as_array().unwrap().iter().map(|level| level["key"].as_str().unwrap()).collect();
        assert_eq!(keys.last(), Some(&"hyper"), "o nível novo entra depois do ultra");
        assert_eq!(json.as_array().unwrap().last().unwrap()["description"], "Beyond ultra");
        let old_levels = Effort::list(&["low", "medium", "max"]);
        assert_eq!(scale.closest_supported(&hyper, &old_levels), Effort::from_key("max"), "um agente em hyper que troca de modelo fica no máximo");
    }
}
