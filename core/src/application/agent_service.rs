//! Agentes e filas de orquestração.
//! Agentes: os padrões (fixos; mudam o LLM e as instruções adicionais) e os personalizados. O Assistente é o agente do
//! chat livre, fora das filas. Cada agente usa o LLM global (o padrão) ou um específico.
//! Filas: a padrão (composição travada; muda só onde para e espera o usuário) e as personalizadas, cuja ordem precisa
//! respeitar as etapas dos agentes obrigatórios.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::application::catalog_service::CatalogService;
use crate::application::error::AppError;
use crate::application::ports::{AgentRepository, StoredAgents};
use crate::domain::agent::{
    normalized_extra_instructions, AgentDraft, AgentProfile, AgentRole, ModelRef, ModelSource, DEFAULT_AGENT_MODEL, DEFAULT_AGENT_PROVIDER,
    MAX_EXTRA_INSTRUCTIONS_CHARS,
};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::queue::{
    default_queue_name, migrated_queue_name, migrate_legacy_order, sequence_problem, validate_agent_ids,
    validate_sequence, validate_step_policies, validate_unattended_returns, OrchestrationQueue, OrderProblem, QueueDraft, QueueFlow,
    DEFAULT_QUEUE_ID,
};

const CUSTOM_AGENT_ID_PREFIX: &str = "custom-";
const CUSTOM_QUEUE_ID_PREFIX: &str = "queue-";

#[derive(Clone)]
struct AgentState {
    custom: Vec<AgentProfile>,
    built_in_models: BTreeMap<String, Vec<ModelRef>>,
    model_sources: BTreeMap<String, ModelSource>,
    global_model: Option<ModelRef>,
    built_in_instructions: BTreeMap<String, String>,
    queues: Vec<OrchestrationQueue>,
    default_queue_flow: QueueFlow,
}

/// O que o usuário muda num agente padrão: de onde vem o LLM, os LLMs dele e as instruções adicionais.
#[derive(Debug, Clone)]
pub struct BuiltInSettings {
    pub model_source: ModelSource,
    pub models: Vec<ModelRef>,
    pub extra_instructions: String,
}

impl AgentState {
    fn to_stored(&self) -> StoredAgents {
        StoredAgents {
            custom_agents: self.custom.clone(),
            built_in_models: self.built_in_models.clone(),
            model_sources: self.model_sources.clone(),
            global_model: self.global_model.clone(),
            built_in_instructions: self.built_in_instructions.clone(),
            custom_queues: self.queues.clone(),
            default_queue_flow: self.default_queue_flow.clone(),
            order: vec![],
        }
    }
}

/// Os agentes padrão no idioma em uso (nome, descrição e instruções não são gravados).
pub type BuiltInAgents = fn() -> Vec<AgentProfile>;

pub struct AgentService {
    built_ins: BuiltInAgents,
    default_queue: OrchestrationQueue,
    catalog: Arc<CatalogService>,
    repository: Arc<dyn AgentRepository>,
    state: Mutex<AgentState>,
}

impl AgentService {
    pub fn new(built_ins: BuiltInAgents, catalog: Arc<CatalogService>, repository: Arc<dyn AgentRepository>) -> Self {
        let default_queue = OrchestrationQueue {
            id: DEFAULT_QUEUE_ID.into(),
            name: String::new(),
            agent_ids: built_ins().iter().filter(|a| a.is_orchestrated).map(|a| a.id.clone()).collect(),
            is_built_in: true,
            flow: QueueFlow::default(),
        };
        let stored = repository.load();
        let mut state = AgentState {
            custom: stored.custom_agents,
            built_in_models: stored.built_in_models,
            model_sources: stored.model_sources,
            global_model: stored.global_model,
            built_in_instructions: stored.built_in_instructions,
            queues: stored.custom_queues,
            default_queue_flow: stored.default_queue_flow,
        };

        // LLMs gravados por versões anteriores: os de provedores que não existem mais no app são descartados, e apelidos de
        // modelo passam a ser gravados com o id real. O agente que ficar sem LLM pede um novo.
        let mut has_legacy_models = false;
        let models = state.custom.iter_mut().map(|a| &mut a.models).chain(state.built_in_models.values_mut());
        for models in models {
            let current = canonical_models(&catalog, models).into_iter().filter(|m| catalog.find_provider(&m.provider_id).is_some()).collect();
            has_legacy_models |= current != *models;
            *models = current;
        }
        if let Some(global) = state.global_model.take() {
            let current = Some(catalog.canonical_ref(&global)).filter(|m| catalog.find_provider(&m.provider_id).is_some());
            has_legacy_models |= current.as_ref() != Some(&global);
            state.global_model = current;
        }
        if has_legacy_models {
            let _ = repository.save(&state.to_stored());
        }

        // Versões anteriores tinham uma fila única: se ela usava agentes personalizados, vira uma fila personalizada.
        let all_agents: Vec<AgentProfile> = built_ins().iter().chain(&state.custom).cloned().collect();
        if let Some(agent_ids) = migrate_legacy_order(&stored.order, &all_agents) {
            state.queues.push(OrchestrationQueue {
                id: new_queue_id(),
                name: migrated_queue_name().into(),
                agent_ids,
                is_built_in: false,
                flow: QueueFlow::default(),
            });
            // Grava já, para o id da fila migrada não mudar a cada abertura (conversas apontam para ele).
            let _ = repository.save(&state.to_stored());
        }
        Self { built_ins, default_queue, catalog, repository, state: Mutex::new(state) }
    }

    /// Agentes padrão (o Assistente primeiro, depois na ordem da fila padrão) e em seguida os personalizados.
    pub fn list(&self) -> Vec<AgentProfile> {
        let state = self.state.lock().unwrap();
        (self.built_ins)().iter().chain(&state.custom).filter_map(|a| self.find_in(&state, &a.id)).collect()
    }

    pub fn find(&self, agent_id: &str) -> Option<AgentProfile> {
        self.find_in(&self.state.lock().unwrap(), agent_id)
    }

    /// Agente do chat livre, sem orquestração (com as instruções adicionais do usuário).
    pub fn general_agent(&self) -> AgentProfile {
        let general = (self.built_ins)().into_iter().find(|a| a.role == AgentRole::General).expect("as sementes têm um agente geral");
        self.find(&general.id).expect("agente padrão sempre existe")
    }

    /// Quem publica o trabalho aprovado, em qualquer fila (com o LLM e as instruções que o usuário deu a ele).
    pub fn publisher(&self) -> AgentProfile {
        let publisher = (self.built_ins)().into_iter().find(|a| a.role == AgentRole::Publisher).expect("as sementes têm um Publicador");
        self.find(&publisher.id).expect("agente padrão sempre existe")
    }

    /// LLM e esforço globais dos agentes (nenhum até o usuário escolher).
    pub fn global_model(&self) -> Option<ModelRef> {
        self.state.lock().unwrap().global_model.clone()
    }

    /// Troca o LLM global: vale na hora para todo agente que o usa (inclusive numa execução em andamento, a partir do
    /// próximo agente).
    pub fn set_global_model(&self, model: Option<ModelRef>) -> Result<Vec<AgentProfile>, AppError> {
        let model = model.map(|m| self.catalog.canonical_ref(&m));
        self.validate_catalog(model.as_slice())?;
        self.update_state(|state| {
            state.global_model = model;
            Ok(())
        })?;
        Ok(self.list())
    }

    pub fn create(&self, draft: AgentDraft) -> Result<Vec<AgentProfile>, AppError> {
        self.create_agent(draft)?;
        Ok(self.list())
    }

    /// Confere o rascunho de um agente personalizado sem gravar: o mesmo que `create` exige. Devolve o rascunho normalizado.
    pub fn validate_new_agent(&self, draft: AgentDraft) -> Result<AgentDraft, AppError> {
        let mut draft = draft.normalized().map_err(AppError::RuleViolated)?;
        draft.models = canonical_models(&self.catalog, &draft.models);
        self.validate_model_choice(AgentRole::Custom, draft.model_source, &draft.models)?;
        Ok(draft)
    }

    /// Cria um agente personalizado e devolve o perfil dele (com o LLM global aplicado).
    pub fn create_agent(&self, draft: AgentDraft) -> Result<AgentProfile, AppError> {
        let draft = self.validate_new_agent(draft)?;
        let agent = AgentProfile {
            id: format!("{CUSTOM_AGENT_ID_PREFIX}{}", uuid::Uuid::new_v4()),
            name: draft.name,
            description: draft.description,
            system_prompt: draft.system_prompt,
            provider_id: DEFAULT_AGENT_PROVIDER.into(),
            model: DEFAULT_AGENT_MODEL.into(),
            appearance: draft.appearance,
            role: AgentRole::Custom,
            models: draft.models,
            uses_global_model: false,
            own_models: vec![],
            extra_instructions: String::new(),
            max_extra_instructions: 0,
            capabilities: vec![],
            max_models: 0,
            stage: None,
            phase: draft.phase,
            is_built_in: false,
            is_orchestrated: AgentRole::Custom.is_orchestrated(),
        };
        let agent_id = agent.id.clone();
        self.update_state(|state| {
            state.model_sources.insert(agent.id.clone(), draft.model_source);
            state.custom.push(agent);
            Ok(())
        })?;
        self.find(&agent_id).ok_or_else(|| agent_not_found(&agent_id))
    }

    /// Edita um agente personalizado (dados e LLM).
    pub fn update(&self, agent_id: &str, draft: AgentDraft) -> Result<Vec<AgentProfile>, AppError> {
        self.require_custom(agent_id)?;
        let mut draft = draft.normalized().map_err(AppError::RuleViolated)?;
        draft.models = canonical_models(&self.catalog, &draft.models);
        self.validate_model_choice(AgentRole::Custom, draft.model_source, &draft.models)?;
        self.update_state(|state| {
            let agent = state.custom.iter_mut().find(|a| a.id == agent_id).expect("conferido em require_custom");
            agent.name = draft.name;
            agent.description = draft.description;
            agent.system_prompt = draft.system_prompt;
            agent.appearance = draft.appearance;
            agent.phase = draft.phase;
            store_model_choice(state, agent_id, draft.model_source, draft.models);
            Ok(())
        })?;
        Ok(self.list())
    }

    /// LLMs específicos de qualquer agente orquestrado (ele deixa de usar o global).
    pub fn set_models(&self, agent_id: &str, models: Vec<ModelRef>) -> Result<Vec<AgentProfile>, AppError> {
        self.set_model_choice(agent_id, ModelSource::Specific, models)
    }

    /// De onde vem o LLM de qualquer agente orquestrado e os LLMs dele (específico, ou os juízes extras do Revisor no global).
    pub fn set_model_choice(&self, agent_id: &str, source: ModelSource, models: Vec<ModelRef>) -> Result<Vec<AgentProfile>, AppError> {
        let agent = self.find(agent_id).ok_or_else(|| agent_not_found(agent_id))?;
        let models = canonical_models(&self.catalog, &models);
        self.validate_model_choice(agent.role, source, &models)?;
        self.update_state(|state| {
            store_model_choice(state, agent_id, source, models);
            Ok(())
        })?;
        Ok(self.list())
    }

    /// Edição de um agente padrão: o LLM (global ou específico) e as instruções adicionais, somadas às do papel. O
    /// Assistente só recebe as instruções (o LLM dele é o do compositor).
    pub fn configure_built_in(&self, agent_id: &str, settings: BuiltInSettings) -> Result<Vec<AgentProfile>, AppError> {
        let agent = self.find(agent_id).ok_or_else(|| agent_not_found(agent_id))?;
        if !agent.is_built_in {
            return Err(AppError::RuleViolated(
                tr(
                    "Só os agentes padrão são configurados assim; edite o personalizado.",
                    "Only default agents are configured this way; edit the custom agent instead.",
                )
                .into(),
            ));
        }
        let extra_instructions = normalized_extra_instructions(&settings.extra_instructions).map_err(AppError::RuleViolated)?;
        let has_models = agent.max_models > 0;
        let models = canonical_models(&self.catalog, &settings.models);
        if has_models {
            self.validate_model_choice(agent.role, settings.model_source, &models)?;
        }
        self.update_state(|state| {
            if has_models {
                store_model_choice(state, agent_id, settings.model_source, models);
            }
            if extra_instructions.is_empty() {
                state.built_in_instructions.remove(agent_id);
            } else {
                state.built_in_instructions.insert(agent_id.to_string(), extra_instructions);
            }
            Ok(())
        })?;
        Ok(self.list())
    }

    /// Exclui um agente personalizado que não esteja em nenhuma fila.
    pub fn delete(&self, agent_id: &str) -> Result<Vec<AgentProfile>, AppError> {
        self.require_custom(agent_id)?;
        self.update_state(|state| {
            let using: Vec<&str> =
                state.queues.iter().filter(|q| q.agent_ids.iter().any(|id| id == agent_id)).map(|q| q.name.as_str()).collect();
            if !using.is_empty() {
                let queues = using.join(", ");
                return Err(match locale() {
                    Locale::PtBr => format!("Remova o agente das filas antes de excluí-lo: {queues}."),
                    Locale::En => format!("Remove the agent from the queues before deleting it: {queues}."),
                });
            }
            state.custom.retain(|a| a.id != agent_id);
            state.model_sources.remove(agent_id);
            Ok(())
        })?;
        Ok(self.list())
    }

    /// A fila padrão primeiro, depois as personalizadas na ordem de criação.
    pub fn list_queues(&self) -> Vec<OrchestrationQueue> {
        let state = self.state.lock().unwrap();
        let default_queue =
            OrchestrationQueue { name: default_queue_name().into(), flow: state.default_queue_flow.clone(), ..self.default_queue.clone() };
        std::iter::once(default_queue).chain(state.queues.iter().cloned()).collect()
    }

    pub fn find_queue(&self, queue_id: &str) -> Option<OrchestrationQueue> {
        self.list_queues().into_iter().find(|q| q.id == queue_id)
    }

    pub fn create_queue(&self, draft: QueueDraft) -> Result<Vec<OrchestrationQueue>, AppError> {
        self.create_queue_returning(draft)?;
        Ok(self.list_queues())
    }

    /// Cria uma fila personalizada e devolve a fila criada.
    pub fn create_queue_returning(&self, draft: QueueDraft) -> Result<OrchestrationQueue, AppError> {
        let draft = self.validated_queue(draft)?;
        let queue = OrchestrationQueue {
            id: new_queue_id(),
            name: draft.name,
            agent_ids: draft.agent_ids,
            is_built_in: false,
            flow: draft.flow,
        };
        self.update_state(|state| {
            state.queues.push(queue.clone());
            Ok(())
        })?;
        Ok(queue)
    }

    pub fn update_queue(&self, queue_id: &str, draft: QueueDraft) -> Result<Vec<OrchestrationQueue>, AppError> {
        self.require_custom_queue(queue_id)?;
        let draft = self.validated_queue(draft)?;
        self.update_state(|state| {
            let queue = state.queues.iter_mut().find(|q| q.id == queue_id).expect("conferido em require_custom_queue");
            queue.name = draft.name;
            queue.agent_ids = draft.agent_ids;
            queue.flow = draft.flow;
            Ok(())
        })?;
        Ok(self.list_queues())
    }

    /// Onde a fila para e espera o usuário: em qualquer fila, inclusive na padrão (que só muda nisso).
    pub fn set_queue_flow(&self, queue_id: &str, flow: QueueFlow) -> Result<Vec<OrchestrationQueue>, AppError> {
        let queue = self.find_queue(queue_id).ok_or_else(|| queue_not_found(queue_id))?;
        validate_unattended_returns(flow.max_unattended_returns).map_err(AppError::RuleViolated)?;
        validate_step_policies(&flow.step_policies, &self.queue_agents(&queue.agent_ids)?).map_err(AppError::RuleViolated)?;
        self.update_state(|state| {
            if queue.is_built_in {
                state.default_queue_flow = flow;
            } else if let Some(custom) = state.queues.iter_mut().find(|q| q.id == queue_id) {
                custom.flow = flow;
            }
            Ok(())
        })?;
        Ok(self.list_queues())
    }

    pub fn delete_queue(&self, queue_id: &str) -> Result<Vec<OrchestrationQueue>, AppError> {
        self.require_custom_queue(queue_id)?;
        self.update_state(|state| {
            state.queues.retain(|q| q.id != queue_id);
            Ok(())
        })?;
        Ok(self.list_queues())
    }

    /// Composição da fila para o editor, que avisa enquanto o usuário arrasta: não vazia, sem repetição e com agentes
    /// existentes (senão, erro). O problema de ordem volta como resultado, com o agente, para o editor destacar a linha dele.
    pub fn validate_queue_order(&self, agent_ids: &[String]) -> Result<Option<OrderProblem>, AppError> {
        let agents = self.queue_agents(agent_ids)?;
        Ok(sequence_problem(&agents))
    }

    /// Agentes da fila, na ordem: não vazia, sem repetição e todos existentes.
    fn queue_agents(&self, agent_ids: &[String]) -> Result<Vec<AgentProfile>, AppError> {
        validate_agent_ids(agent_ids).map_err(AppError::RuleViolated)?;
        agent_ids.iter().map(|id| self.find(id).ok_or_else(|| agent_not_found(id))).collect()
    }

    /// Confere uma fila sem gravar: o mesmo que `create_queue` exige. Devolve o rascunho normalizado.
    pub fn validated_queue(&self, draft: QueueDraft) -> Result<QueueDraft, AppError> {
        let draft = draft.normalized().map_err(AppError::RuleViolated)?;
        let agents = self.queue_agents(&draft.agent_ids)?;
        validate_sequence(&agents).map_err(AppError::RuleViolated)?;
        validate_unattended_returns(draft.flow.max_unattended_returns).map_err(AppError::RuleViolated)?;
        validate_step_policies(&draft.flow.step_policies, &agents).map_err(AppError::RuleViolated)?;
        Ok(draft)
    }

    fn require_custom(&self, agent_id: &str) -> Result<(), AppError> {
        match self.find(agent_id) {
            None => Err(agent_not_found(agent_id)),
            Some(agent) if agent.is_built_in => {
                Err(AppError::RuleViolated(
                    tr(
                        "Agentes padrão não podem ser editados nem excluídos; só o LLM pode ser trocado.",
                        "Default agents cannot be edited or deleted; only the LLM can be changed.",
                    )
                    .into(),
                ))
            }
            Some(_) => Ok(()),
        }
    }

    fn require_custom_queue(&self, queue_id: &str) -> Result<(), AppError> {
        match self.find_queue(queue_id) {
            None => Err(queue_not_found(queue_id)),
            Some(queue) if queue.is_built_in => {
                Err(AppError::RuleViolated(
                    tr(
                        "A composição da fila padrão não pode ser alterada, e ela não pode ser excluída.",
                        "The Default queue's lineup cannot be changed, and it cannot be deleted.",
                    )
                    .into(),
                ))
            }
            Some(_) => Ok(()),
        }
    }

    /// Regras do papel para a escolha (quantidade, repetição, juízes extras) e existência de cada modelo no catálogo.
    fn validate_model_choice(&self, role: AgentRole, source: ModelSource, models: &[ModelRef]) -> Result<(), AppError> {
        role.validate_model_choice(source, models).map_err(AppError::RuleViolated)?;
        self.validate_catalog(models)
    }

    /// Cada modelo existe no catálogo de provedores.
    fn validate_catalog(&self, models: &[ModelRef]) -> Result<(), AppError> {
        let unknown = models.iter().find(|m| !self.catalog.has_model(&m.provider_id, &m.model));
        match unknown {
            Some(m) => Err(AppError::RuleViolated(match locale() {
                Locale::PtBr => format!("O modelo '{}' de '{}' não está no catálogo.", m.model, m.provider_id),
                Locale::En => format!("Model '{}' of '{}' is not in the catalog.", m.model, m.provider_id),
            })),
            None => Ok(()),
        }
    }

    /// Perfil com os LLMs com que atua (o global aplicado), a escolha dele, as instruções adicionais (agentes padrão) e
    /// os dados derivados do papel.
    fn find_in(&self, state: &AgentState, agent_id: &str) -> Option<AgentProfile> {
        let mut agent = (self.built_ins)().into_iter().chain(state.custom.iter().cloned()).find(|a| a.id == agent_id)?;
        let saved = if agent.is_built_in { state.built_in_models.get(agent_id).cloned().unwrap_or_default() } else { agent.models.clone() };
        let source = state.model_sources.get(agent_id).copied().unwrap_or_else(|| ModelSource::of_saved(&saved));
        // LLM que não está no catálogo do provedor (descontinuado, ou da época dos provedores por API) não aparece nem é
        // usado; a escolha gravada fica, para o caso de o modelo voltar quando a CLI atualizar a lista.
        let in_catalog = |m: &ModelRef| self.catalog.has_model(&m.provider_id, &m.model);
        let own: Vec<ModelRef> = saved.into_iter().filter(|m| in_catalog(m)).collect();
        let global = state.global_model.as_ref().filter(|m| in_catalog(m));
        agent.models = agent.role.resolve_models(source, &own, global);
        agent.uses_global_model = agent.role.max_models() > 0 && source == ModelSource::Global;
        agent.own_models = own;
        if agent.is_built_in {
            agent.extra_instructions = state.built_in_instructions.get(agent_id).cloned().unwrap_or_default();
            agent.max_extra_instructions = MAX_EXTRA_INSTRUCTIONS_CHARS;
        }
        agent.capabilities = agent.role.capabilities(&agent.models);
        agent.max_models = agent.role.max_models();
        agent.stage = agent.queue_stage();
        Some(agent)
    }

    /// Aplica a alteração numa cópia e persiste; se a regra ou a gravação falhar, nada muda.
    fn update_state(&self, change: impl FnOnce(&mut AgentState) -> Result<(), String>) -> Result<(), AppError> {
        let mut state = self.state.lock().unwrap();
        let mut next = state.clone();
        change(&mut next).map_err(AppError::RuleViolated)?;
        self.repository.save(&next.to_stored()).map_err(AppError::Internal)?;
        *state = next;
        Ok(())
    }
}

/// Grava a escolha de LLM do agente: no perfil (personalizado) ou à parte (padrão), e de onde ele vem.
fn store_model_choice(state: &mut AgentState, agent_id: &str, source: ModelSource, models: Vec<ModelRef>) {
    match state.custom.iter_mut().find(|a| a.id == agent_id) {
        Some(custom) => custom.models = models,
        None if models.is_empty() => _ = state.built_in_models.remove(agent_id),
        None => _ = state.built_in_models.insert(agent_id.to_string(), models),
    }
    state.model_sources.insert(agent_id.to_string(), source);
}

fn canonical_models(catalog: &CatalogService, models: &[ModelRef]) -> Vec<ModelRef> {
    models.iter().map(|m| catalog.canonical_ref(m)).collect()
}

fn new_queue_id() -> String {
    format!("{CUSTOM_QUEUE_ID_PREFIX}{}", uuid::Uuid::new_v4())
}

fn agent_not_found(agent_id: &str) -> AppError {
    AppError::NotFound(format!("{} '{agent_id}'", tr("agente", "agent")))
}

fn queue_not_found(queue_id: &str) -> AppError {
    AppError::NotFound(format!("{} '{queue_id}'", tr("fila", "queue")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::providers::all_providers;
    use crate::adapters::outbound::seed::default_agents;
    use crate::adapters::outbound::storage::memory::InMemoryAgentRepository;
    use crate::domain::agent::{AgentAppearance, AgentCapability, MAX_REVIEW_JUDGES};

    fn service_with(repository: Arc<InMemoryAgentRepository>) -> AgentService {
        let catalog = CatalogService::new(all_providers(&std::env::temp_dir().join("orquestra-testes"), true));
        AgentService::new(default_agents, Arc::new(catalog), repository)
    }

    fn service() -> AgentService {
        service_with(Arc::new(InMemoryAgentRepository::default()))
    }

    fn draft(name: &str) -> AgentDraft {
        AgentDraft {
            name: name.into(),
            description: "Escreve a documentação".into(),
            system_prompt: "Você documenta o que foi feito.".into(),
            appearance: AgentAppearance { glyph: "book".into(), color: "#bf3989".into() },
            models: vec![],
            model_source: ModelSource::Global,
            phase: crate::domain::agent::AgentPhase::Free,
        }
    }

    fn queue(name: &str, agent_ids: &[&str]) -> QueueDraft {
        QueueDraft {
            name: name.into(),
            agent_ids: agent_ids.iter().map(|id| id.to_string()).collect(),
            flow: QueueFlow::default(),
        }
    }

    fn model(provider_id: &str, model: &str) -> ModelRef {
        ModelRef { provider_id: provider_id.into(), model: model.into(), effort: Default::default() }
    }

    fn names(agents: &[AgentProfile]) -> Vec<&str> {
        agents.iter().map(|a| a.name.as_str()).collect()
    }

    fn created_agent_id(service: &AgentService, name: &str) -> String {
        service.create(draft(name)).unwrap().into_iter().find(|a| a.name == name).unwrap().id
    }

    #[test]
    fn lists_built_ins_and_the_locked_default_queue() {
        let service = service();
        assert_eq!(names(&service.list()), ["Assistente", "Planejador", "Desenvolvedor", "Testador", "Revisor", "Publicador"]);
        let queues = service.list_queues();
        assert_eq!(queues.len(), 1);
        assert_eq!(queues[0].id, DEFAULT_QUEUE_ID);
        assert_eq!(queues[0].agent_ids, ["planner", "developer", "tester", "reviewer", "publisher"]);
        assert_eq!(service.publisher().id, "publisher");
        assert!(service.update_queue(DEFAULT_QUEUE_ID, queue("X", &["developer"])).is_err());
        assert!(service.delete_queue(DEFAULT_QUEUE_ID).is_err());
        assert_eq!(service.general_agent().id, "assistant");
    }

    #[test]
    fn custom_queue_mixes_agents_in_a_sensible_order_and_persists() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let service = service_with(repository.clone());
        let doc = created_agent_id(&service, "Documentador");

        let queues = service.create_queue(queue(" Sem testes ", &["planner", "developer", &doc, "reviewer"])).unwrap();
        let created = queues.last().unwrap();
        assert_eq!(created.name, "Sem testes");
        assert!(created.id.starts_with(CUSTOM_QUEUE_ID_PREFIX) && !created.is_built_in);

        assert!(service.create_queue(queue("Invertida", &["reviewer", "developer"])).is_err(), "verificar antes de desenvolver");
        assert!(service.create_queue(queue("Com Assistente", &["assistant", "developer"])).is_err());
        assert!(service.create_queue(queue("Fantasma", &["nao-existe"])).is_err());
        assert!(service.create_queue(queue("Vazia", &[])).is_err());
        let order_problem = service.validate_queue_order(&["tester".into(), "planner".into()]).unwrap();
        let expected = OrderProblem { agent_id: "planner".into(), message: "Planejador precisa vir antes de Testador.".into() };
        assert_eq!(order_problem, Some(expected), "o problema aponta o agente fora do lugar");
        assert_eq!(service.validate_queue_order(&["planner".into(), "tester".into()]).unwrap(), None);
        assert!(service.validate_queue_order(&[]).is_err());

        let reloaded = service_with(repository);
        assert_eq!(reloaded.list_queues().len(), 2);
        assert_eq!(reloaded.find_queue(&created.id).unwrap().agent_ids[2], doc);
    }

    #[test]
    fn edits_and_deletes_custom_queue() {
        let service = service();
        let id = service.create_queue(queue("Rápida", &["developer"])).unwrap().pop().unwrap().id;
        let updated = service.update_queue(&id, queue("Rápida e revisada", &["developer", "reviewer"])).unwrap().pop().unwrap();
        assert_eq!((updated.name.as_str(), updated.agent_ids.len()), ("Rápida e revisada", 2));
        assert_eq!(service.delete_queue(&id).unwrap().len(), 1);
    }

    #[test]
    fn agent_used_by_a_queue_cannot_be_deleted() {
        let service = service();
        let doc = created_agent_id(&service, "Documentador");
        let queue_id = service.create_queue(queue("Documentada", &["developer", &doc])).unwrap().pop().unwrap().id;
        let error = service.delete(&doc).unwrap_err();
        assert!(matches!(error, AppError::RuleViolated(ref m) if m.contains("Documentada")));

        service.delete_queue(&queue_id).unwrap();
        assert_eq!(service.delete(&doc).unwrap().len(), 6);
    }

    #[test]
    fn flow_changes_in_any_queue_and_persists_while_the_default_composition_stays_locked() {
        use crate::domain::queue::{PlanApproval, PublicationMode, RecoveryMode, ResultApproval};
        let repository = Arc::new(InMemoryAgentRepository::default());
        let service = service_with(repository.clone());
        let initial = service.find_queue(DEFAULT_QUEUE_ID).unwrap().flow;
        assert_eq!(initial, QueueFlow::default(), "começa pedindo a aprovação e esperando o botão");

        let quick = QueueFlow {
            plan_approval: PlanApproval::Never,
            publication: PublicationMode::Automatic,
            step_policies: [("tester".to_string(), ResultApproval::Always)].into(),
            recovery: RecoveryMode::Orchestrator,
            max_unattended_returns: 10,
        };
        service.set_queue_flow(DEFAULT_QUEUE_ID, quick.clone()).unwrap();
        let mut custom = queue("Revisada", &["developer", "reviewer"]);
        custom.flow = QueueFlow {
            plan_approval: PlanApproval::WhenInDoubt,
            publication: PublicationMode::ApproveEachStep,
            step_policies: [("developer".to_string(), ResultApproval::WhenInDoubt)].into(),
            recovery: RecoveryMode::AskFirst,
            ..QueueFlow::default()
        };
        let custom_id = service.create_queue(custom.clone()).unwrap().pop().unwrap().id;

        let reloaded = service_with(repository);
        assert_eq!(reloaded.find_queue(DEFAULT_QUEUE_ID).unwrap().flow, quick);
        assert_eq!(reloaded.find_queue(&custom_id).unwrap().flow, custom.flow);
        assert_eq!(reloaded.find_queue(DEFAULT_QUEUE_ID).unwrap().agent_ids, ["planner", "developer", "tester", "reviewer", "publisher"]);
        reloaded.set_queue_flow(&custom_id, QueueFlow::default()).unwrap();
        assert_eq!(reloaded.find_queue(&custom_id).unwrap().flow, QueueFlow::default());
        assert!(matches!(reloaded.set_queue_flow("sumiu", quick), Err(AppError::NotFound(_))));
        for max_unattended_returns in [0, 11] {
            let out_of_range = QueueFlow { max_unattended_returns, ..QueueFlow::default() };
            assert!(matches!(reloaded.set_queue_flow(DEFAULT_QUEUE_ID, out_of_range.clone()), Err(AppError::RuleViolated(_))));
            let mut unlimited = queue("Sem fim", &["developer"]);
            unlimited.flow = out_of_range;
            assert!(matches!(reloaded.create_queue(unlimited), Err(AppError::RuleViolated(_))));
        }
        // O mesmo agente pode ter outra regra em outra fila; regra de quem não está na fila (ou do Planejador) é recusada.
        let outside = QueueFlow { step_policies: [("tester".to_string(), ResultApproval::Always)].into(), ..QueueFlow::default() };
        assert!(matches!(reloaded.set_queue_flow(&custom_id, outside), Err(AppError::RuleViolated(_))));
        let planner = QueueFlow { step_policies: [("planner".to_string(), ResultApproval::Always)].into(), ..QueueFlow::default() };
        assert!(matches!(reloaded.set_queue_flow(DEFAULT_QUEUE_ID, planner.clone()), Err(AppError::RuleViolated(_))));
        let mut with_planner = queue("Com plano", &["planner", "developer"]);
        with_planner.flow = planner;
        assert!(matches!(reloaded.create_queue(with_planner), Err(AppError::RuleViolated(_))));
        assert!(reloaded.update_queue(DEFAULT_QUEUE_ID, queue("X", &["developer"])).is_err(), "a composição continua travada");
    }

    #[test]
    fn legacy_single_order_with_custom_agents_becomes_a_queue_once() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let doc = {
            let service = service_with(repository.clone());
            created_agent_id(&service, "Documentador")
        };
        let mut legacy = repository.load();
        legacy.order = ["assistant", "planner", &doc, "developer", "tester", "reviewer"].map(String::from).to_vec();
        repository.save(&legacy).unwrap();

        let migrated = service_with(repository.clone()).list_queues();
        assert_eq!(migrated[1].name, migrated_queue_name());
        assert_eq!(migrated[1].agent_ids, ["planner", doc.as_str(), "developer", "tester", "reviewer"]);
        assert!(repository.load().order.is_empty(), "a ordem antiga não é mais gravada");
        assert_eq!(service_with(repository).list_queues(), migrated, "migra uma vez, com id estável");
    }

    #[test]
    fn built_ins_only_change_their_llm_and_it_persists() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let service = service_with(repository.clone());
        assert!(matches!(service.delete("planner"), Err(AppError::RuleViolated(_))));
        assert!(matches!(service.update("planner", draft("X")), Err(AppError::RuleViolated(_))));
        assert!(matches!(service.delete("nao-existe"), Err(AppError::NotFound(_))));
        assert!(service.set_models("assistant", vec![model("anthropic", "claude-opus-5-5")]).is_err(), "usa o modelo do compositor");

        service.set_models("developer", vec![model("openai", "gpt-6.1-sol")]).unwrap();
        let reloaded = service_with(repository);
        assert_eq!(reloaded.find("developer").unwrap().models, [model("openai", "gpt-6.1-sol")]);
        assert!(reloaded.find("planner").unwrap().models.is_empty());
    }

    #[test]
    fn agents_use_the_global_llm_by_default_and_the_reviewer_adds_extra_judges() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let mut legacy = repository.load();
        // Quem já tinha LLM antes do global fica com ele.
        legacy.built_in_models.insert("tester".into(), vec![model("openai", "gpt-6-luna")]);
        repository.save(&legacy).unwrap();
        let service = service_with(repository.clone());
        let planner = service.find("planner").unwrap();
        assert!(planner.uses_global_model && planner.models.is_empty(), "sem global definido, ainda sem LLM");
        assert!(!service.find("tester").unwrap().uses_global_model);
        assert!(!service.find("assistant").unwrap().uses_global_model, "o Assistente usa o compositor");

        let opus = model("anthropic", "claude-opus-5-5");
        service.set_global_model(Some(opus.clone())).unwrap();
        assert_eq!(service.find("planner").unwrap().models, [opus.clone()]);
        assert_eq!(service.find("tester").unwrap().models, [model("openai", "gpt-6-luna")]);
        assert!(service.find("assistant").unwrap().models.is_empty());
        assert!(service.set_global_model(Some(model("anthropic", "modelo-inventado"))).is_err());

        // Revisor no global: o global é o primeiro juiz e os escolhidos entram como extras.
        let luna = model("openai", "gpt-6-luna");
        service.set_model_choice("reviewer", ModelSource::Global, vec![luna.clone()]).unwrap();
        let reviewer = service.find("reviewer").unwrap();
        assert_eq!((reviewer.models, reviewer.own_models, reviewer.uses_global_model), (vec![opus.clone(), luna.clone()], vec![luna.clone()], true));
        assert!(service.set_model_choice("developer", ModelSource::Global, vec![luna.clone()]).is_err(), "no global não há LLM próprio");

        // Um agente volta ao global depois de ter um específico, e tudo persiste.
        service.set_models("developer", vec![luna.clone()]).unwrap();
        service.set_model_choice("developer", ModelSource::Global, vec![]).unwrap();
        let reloaded = service_with(repository);
        assert_eq!(reloaded.global_model(), Some(opus.clone()));
        assert_eq!(reloaded.find("developer").unwrap().models, [opus.clone()]);
        assert_eq!(reloaded.find("reviewer").unwrap().models, [opus, luna]);
        reloaded.set_global_model(None).unwrap();
        assert!(reloaded.find("planner").unwrap().models.is_empty());
    }

    #[test]
    fn built_ins_take_extra_instructions_after_their_own() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let service = service_with(repository.clone());
        let settings = |extra: &str| BuiltInSettings { model_source: ModelSource::Global, models: vec![], extra_instructions: extra.into() };
        service.configure_built_in("planner", settings("  Planos curtos, em tópicos. ")).unwrap();
        service.configure_built_in("assistant", settings("Responda em português.")).unwrap();
        let reloaded = service_with(repository.clone());
        let planner = reloaded.find("planner").unwrap();
        assert_eq!(planner.extra_instructions, "Planos curtos, em tópicos.");
        assert!(planner.instructions().starts_with(&planner.system_prompt) && planner.instructions().ends_with("Planos curtos, em tópicos."));
        assert_eq!(reloaded.general_agent().extra_instructions, "Responda em português.", "o chat livre também recebe");

        // Vazio volta às instruções do papel; texto longo demais e agente personalizado são recusados.
        reloaded.configure_built_in("planner", settings(" ")).unwrap();
        assert!(repository.load().built_in_instructions.get("planner").is_none());
        assert!(reloaded.configure_built_in("planner", settings(&"a".repeat(MAX_EXTRA_INSTRUCTIONS_CHARS + 1))).is_err());
        let id = created_agent_id(&reloaded, "Documentador");
        assert!(reloaded.configure_built_in(&id, settings("x")).is_err());
    }

    #[test]
    fn reviewer_takes_a_panel_of_judges_and_others_a_single_llm() {
        let service = service();
        let judges = vec![model("anthropic", "claude-opus-5-5"), model("openai", "gpt-6-luna"), model("anthropic", "claude-sonnet-5-5")];
        let reviewer = service.set_models("reviewer", judges.clone()).unwrap().into_iter().find(|a| a.id == "reviewer").unwrap();
        assert_eq!((reviewer.models, reviewer.max_models, reviewer.stage), (judges.clone(), MAX_REVIEW_JUDGES, Some(3)));
        assert_eq!(service.find("developer").unwrap().max_models, 1);
        assert!(service.set_models("developer", judges).is_err());
        assert!(service.set_models("tester", vec![model("anthropic", "modelo-inventado")]).is_err(), "fora do catálogo");
    }

    #[test]
    fn llms_of_removed_providers_are_dropped_when_loading() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let mut legacy = repository.load();
        // Um provedor que não existe mais no app: o juiz dele sai do painel e o Testador fica sem LLM.
        legacy.built_in_models.insert("reviewer".into(), vec![model("anthropic", "claude-opus-5-5"), model("provedor-removido", "modelo-x")]);
        legacy.built_in_models.insert("tester".into(), vec![model("provedor-removido", "modelo-y")]);
        repository.save(&legacy).unwrap();

        let service = service_with(repository.clone());
        assert_eq!(service.find("reviewer").unwrap().models, [model("anthropic", "claude-opus-5-5")]);
        assert!(service.find("tester").unwrap().models.is_empty());
        assert_eq!(repository.load().built_in_models["reviewer"], [model("anthropic", "claude-opus-5-5")], "gravado já sem o provedor removido");
        assert!(service.set_models("tester", vec![model("provedor-removido", "modelo-x")]).is_err(), "o provedor não existe mais");
    }

    #[test]
    fn llms_missing_from_the_catalog_are_hidden_but_stay_recorded() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let mut legacy = repository.load();
        // gpt-5 era da época dos provedores por API: o Codex não o oferece.
        legacy.built_in_models.insert("developer".into(), vec![model("openai", "gpt-5")]);
        legacy.built_in_models.insert("reviewer".into(), vec![model("openai", "gpt-5"), model("anthropic", "claude-opus-5-5")]);
        repository.save(&legacy).unwrap();

        let service = service_with(repository.clone());
        assert!(service.find("developer").unwrap().models.is_empty(), "o agente pede outro LLM");
        assert_eq!(service.find("reviewer").unwrap().models, [model("anthropic", "claude-opus-5-5")]);
        assert_eq!(repository.load().built_in_models["developer"], [model("openai", "gpt-5")], "a escolha gravada não é apagada");
    }

    #[test]
    fn tester_with_claude_gains_visual_browser_testing() {
        let service = service();
        service.set_models("tester", vec![model("openai", "gpt-6-luna")]).unwrap();
        assert!(service.find("tester").unwrap().capabilities.is_empty());
        service.set_models("tester", vec![model("anthropic", "claude-sonnet-5-5")]).unwrap();
        assert_eq!(service.find("tester").unwrap().capabilities, [AgentCapability::VisualBrowserTesting]);
    }

    #[test]
    fn custom_agents_are_created_edited_and_not_persisting_derived_data() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let service = service_with(repository.clone());
        let id = created_agent_id(&service, "Documentador");
        let agent = service.find(&id).unwrap();
        assert!(id.starts_with(CUSTOM_AGENT_ID_PREFIX) && !agent.is_built_in && agent.role == AgentRole::Custom);
        assert_eq!(agent.appearance.color, "#BF3989", "cor normalizada");

        let agents = service.update(&id, draft("Analista")).unwrap();
        assert_eq!(names(&agents).last(), Some(&"Analista"));
        let stored = serde_json::to_string(&repository.load()).unwrap();
        assert!(!stored.contains("maxModels") && !stored.contains("capabilities") && !stored.contains("\"order\""));
    }

    #[test]
    fn invalid_drafts_change_nothing() {
        let repository = Arc::new(InMemoryAgentRepository::default());
        let service = service_with(repository.clone());
        assert!(service.create(draft(" ")).is_err());
        let mut two_llms = draft("Documentador");
        two_llms.models = vec![model("openai", "gpt-6-luna"), model("openai", "gpt-6-sol")];
        assert!(service.create(two_llms).is_err());
        assert!(service.create_queue(queue(" ", &["developer"])).is_err());
        assert_eq!(service.list().len(), 6);
        assert_eq!(repository.load(), StoredAgents::default(), "nada gravado");
    }
}
