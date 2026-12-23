//! Escolha automática de quem atende um pedido numa fila: monta para onde ele pode ir agora, escolhe o LLM do
//! Orquestrador e pede a decisão (`intent_router`). Nada é executado aqui: a tela envia a mensagem com a escolha.
use serde::Deserialize;

use super::*;
use crate::application::intent_router::{decide_route, RouteInput};
use crate::domain::agent::AgentRole;
use crate::domain::orchestration::{Run, RunKind, RunStatus};
use crate::domain::effort::Effort;
use crate::domain::provider::ProviderStatus;
use crate::domain::routing::{RouteChoice, RouteDecision, RouteKind, RouteOptions};

/// O pedido de escolha automática, como a tela o manda.
pub struct RouteCommand {
    /// Identifica o pedido para cancelar (`cancel_route`).
    pub request_id: String,
    /// Conversa existente; sem ela, um chat novo na fila `queue_id`.
    pub conversation_id: Option<String>,
    pub queue_id: Option<String>,
    pub content: String,
    /// Com quem a execução parada pode continuar, e em que modos.
    pub resume: Vec<ResumeOption>,
    /// O usuário chamou um agente com @: ele atende, e esta escolha (sempre com ele) vale se o texto não disser o que vem
    /// depois ou se o LLM do Orquestrador falhar.
    pub mention_default: Option<RouteChoice>,
    /// O LLM do Orquestrador escolhido nas Configurações; sem ele, o modelo pequeno do provedor do LLM global.
    pub model: Option<RouterModelChoice>,
    pub effort: Option<Effort>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeOption {
    pub agent_id: String,
    pub modes: Vec<AfterRecipient>,
}

/// O LLM do Orquestrador escolhido nas Configurações (o mesmo modelo decide quando algo dá errado).
pub use crate::domain::recovery::ModelChoice as RouterModelChoice;

/// Um modelo que pode ser o LLM do Orquestrador: só os pequenos e baratos das contas prontas.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RouterModel {
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub name: String,
    pub effort_levels: Vec<Effort>,
    /// O padrão: o modelo pequeno do provedor do LLM global.
    pub is_default: bool,
}

/// Com que provedor, modelo e esforço a escolha é pedida.
type RouterCall = (Arc<dyn LlmProvider>, String, Option<Effort>);

/// Enquanto a escolha não volta, o pedido fica registrado para poder ser cancelado; ao sair, sai do registro.
struct RouteReservation<'a> {
    routing: &'a Mutex<HashMap<String, CancelSignal>>,
    request_id: String,
}

impl Drop for RouteReservation<'_> {
    fn drop(&mut self) {
        if let Ok(mut routing) = self.routing.lock() {
            routing.remove(&self.request_id);
        }
    }
}

/// O motivo registrado quando vale o padrão de quem foi chamado com @.
fn mention_reason() -> &'static str {
    tr("Você chamou o agente com @.", "You called the agent with @.")
}

/// Também reconhece a continuação ao fim de uma instrução, mesmo se o roteador estiver indisponível.
fn asks_to_follow(text: &str) -> bool {
    let text = text.trim_matches([' ', ',', '.', '!']);
    ["siga a fila", "siga a fila depois", "continue a fila", "follow the queue", "continue the queue"].iter().any(|suffix| {
        text.strip_suffix(suffix).is_some_and(|before| {
            before.is_empty() || [" e ", " e depois ", ", depois ", ", ", " and ", " and then ", ", then "]
                .iter().any(|separator| before.ends_with(separator))
        })
    })
}

/// Restrições de escrita e pedidos ambíguos continuam passando pelo roteador.
fn explicit_continuation(command: &RouteCommand, agents: &[AgentProfile], previous: Option<&Run>) -> Option<RouteDecision> {
    let text = command.content.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let text = text.trim_end_matches(['.', '!']);
    let follows = |s: &str| matches!(s, "siga a fila" | "siga a fila depois" | "continue a fila" | "follow the queue" | "continue the queue");
    let agent = if let Some(default) = &command.mention_default {
        if !(default.kind == RouteKind::OnlyAgent || default.after == Some(AfterRecipient::ReturnToPrevious)) || default.read_only {
            return None;
        }
        let agent = agents.iter().find(|a| Some(&a.id) == default.agent_id.as_ref())?;
        let rest = text.strip_prefix(&format!("@{}", agent.name.to_lowercase()))?;
        if !asks_to_follow(rest) || ["não ", "nao ", "sem ", "somente ", "apenas ", "only ", "without ", "don't ", "do not "]
            .iter().any(|term| rest.contains(term)) {
            return None;
        }
        agent
    } else if follows(text) {
        let finished = previous.filter(|run| run.kind == RunKind::Task && matches!(run.status, RunStatus::Approved | RunStatus::Completed))?;
        let last = finished.agent_ids.last()?;
        agents.get(agents.iter().position(|a| &a.id == last)? + 1)?
    } else {
        let target = text.strip_prefix("então ").or_else(|| text.strip_prefix("then ")).unwrap_or(text);
        let stage = ["vá para o ", "vá para a ", "avance para o ", "avance para a ", "go to ", "move to "]
            .iter().find_map(|prefix| target.strip_prefix(prefix))?;
        let mut matches = agents.iter().filter(|a| a.name.to_lowercase() == stage || matches!((a.role, stage),
            (AgentRole::Developer, "desenvolvimento" | "development")
            | (AgentRole::Tester, "teste" | "testes" | "testing")
            | (AgentRole::Reviewer, "revisão" | "review")));
        let agent = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        agent
    };
    let read_only = follows(text) && previous.is_some_and(|run| run.read_only);
    let choice = RouteChoice::normalized(RouteKind::FromAgent, Some(agent.id.clone()), None, read_only);
    Some(RouteDecision::Route {
        choice,
        reason: tr("Você pediu para continuar a fila a partir deste agente.", "You asked to continue the queue from this agent.").into(),
    })
}

fn no_router_model() -> &'static str {
    tr(
        "Sem LLM do Orquestrador: defina o LLM global dos agentes (ou escolha o LLM do Orquestrador nas Configurações).",
        "No Orchestrator LLM: set the agents' global LLM (or choose the Orchestrator LLM in Settings).",
    )
}

impl ChatService {
    /// Pede ao LLM do Orquestrador quem atende o pedido. Não executa nada.
    pub async fn route_request(&self, command: RouteCommand) -> Result<RouteDecision, AppError> {
        let conversation = match command.conversation_id.as_deref() {
            Some(id) => Some(self.repository.get(id).map_err(AppError::Internal)?.ok_or_else(|| AppError::NotFound(id.into()))?),
            None => None,
        };
        let queue = match &conversation {
            Some(conversation) => self.queue_of(conversation)?,
            None => {
                let queue_id = command.queue_id.as_deref().unwrap_or_default();
                self.agents.find_queue(queue_id).ok_or_else(|| AppError::NotFound(queue_id.into()))?
            }
        };
        // Com a fila esperando uma decisão, a mensagem já tem para onde ir: não há pedido novo a escolher.
        let is_waiting = conversation.as_ref().and_then(|c| c.run.as_ref()).is_some_and(Run::is_waiting_for_user);
        let previous = conversation.as_ref().and_then(|c| c.run.as_ref());
        if !is_waiting && self.has_publisher(&queue) && previous.is_none_or(|r| r.repositories.is_empty() || (r.kind == RunKind::Task && r.can_deliver())) {
            let publisher = self.agents.publisher();
            if let Some(default) = command.mention_default.as_ref().filter(|c| c.agent_id.as_ref() == Some(&publisher.id)) {
                if default.after != Some(AfterRecipient::ResolveBlocker) && !default.read_only {
                    let text = command.content.to_lowercase();
                    if text.strip_prefix(&format!("@{}", publisher.name.to_lowercase())).is_some_and(asks_to_follow) {
                        let choice = RouteChoice::normalized(RouteKind::FromAgent, Some(publisher.id), None, false);
                        return Ok(RouteDecision::Route { choice, reason: mention_reason().into() });
                    }
                }
                if default.kind == RouteKind::OnlyAgent && previous.is_none_or(|r| r.repositories.is_empty()) {
                    return Ok(RouteDecision::Route { choice: default.clone(), reason: mention_reason().into() });
                }
            }
        }
        let request_agents: Vec<AgentProfile> =
            if is_waiting { Vec::new() } else { self.request_agent_ids(&queue).iter().filter_map(|id| self.agents.find(id)).collect() };
        let resume: Vec<(AgentProfile, Vec<AfterRecipient>)> =
            command.resume.iter().filter_map(|option| Some((self.agents.find(&option.agent_id)?, option.modes.clone()))).collect();
        let mentioned = match &command.mention_default {
            Some(default) => Some(self.mentioned_agent(default, &request_agents, &resume)?),
            None => None,
        };
        if let Some(decision) = explicit_continuation(&command, &request_agents, conversation.as_ref().and_then(|c| c.run.as_ref())) {
            return Ok(decision);
        }
        let fallback = command.mention_default.clone().map(|choice| RouteDecision::Route { choice, reason: mention_reason().into() });
        let (provider, model, effort) = match self.router_model(command.model.as_ref(), command.effort.as_ref()) {
            Ok(call) => call,
            // Sem LLM do Orquestrador, quem foi chamado com @ ainda atende.
            Err(error) => return fallback.ok_or(error),
        };

        let cancel = CancelSignal::default();
        self.routing.lock().unwrap().insert(command.request_id.clone(), cancel.clone());
        let _reservation = RouteReservation { routing: &self.routing, request_id: command.request_id.clone() };
        let history = conversation.as_ref().map(|c| c.messages.as_slice()).unwrap_or_default();
        let agent_name = |id: &str| self.agents.find(id).map(|agent| agent.name);
        let input = RouteInput {
            content: &command.content,
            queue_name: &queue.name,
            request_agents: &request_agents,
            resume: &resume,
            mention: mentioned.as_ref().zip(command.mention_default.as_ref()),
            history,
            agent_name: &agent_name,
        };
        // Chamado com @, um erro do LLM não segura o pedido: vale o padrão. Cancelada pelo usuário, a tela descarta a resposta.
        match decide_route(provider.as_ref(), model, effort, &input, &cancel).await {
            Ok(question @ RouteDecision::Clarify { .. }) => Ok(fallback.unwrap_or(question)),
            Ok(RouteDecision::Route { choice, .. }) if choice.read_only && choice.kind == RouteKind::WholeQueue => {
                // A fila não tem um destinatário específico. Um agente responde pelo histórico.
                let agent = request_agents.iter().find(|agent| !agent.models.is_empty()).or(request_agents.first())
                    .ok_or_else(|| AppError::RuleViolated(no_router_model().into()))?;
                Ok(RouteDecision::Route {
                    choice: RouteChoice::normalized(RouteKind::OnlyAgent, Some(agent.id.clone()), None, true),
                    reason: tr("Consulta sobre a conversa, sem iniciar outra tarefa.", "Conversation question without starting a new task.").into(),
                })
            }
            Ok(decision) => Ok(decision),
            Err(error) => fallback.ok_or(AppError::ProviderUnavailable(error)),
        }
    }

    /// O agente chamado com @, se a escolha padrão dele cabe agora.
    fn mentioned_agent(
        &self,
        default: &RouteChoice,
        request_agents: &[AgentProfile],
        resume: &[(AgentProfile, Vec<AfterRecipient>)],
    ) -> Result<AgentProfile, AppError> {
        let id = default.agent_id.as_deref().unwrap_or_default();
        let options = RouteOptions {
            request_agent_ids: request_agents.iter().map(|agent| agent.id.clone()).collect(),
            resume: resume.iter().map(|(agent, modes)| (agent.id.clone(), modes.clone())).collect(),
            mentioned_agent_id: Some(id.into()),
        };
        options.validate(default).map_err(AppError::RuleViolated)?;
        self.agents.find(id).ok_or_else(|| AppError::NotFound(id.into()))
    }

    /// Cancela a escolha automática em andamento; `false` se ela já tinha voltado.
    pub fn cancel_route(&self, request_id: &str) -> bool {
        let signal = self.routing.lock().unwrap().get(request_id).cloned();
        signal.map(|signal| signal.cancel()).is_some()
    }

    /// Os modelos que podem ser o LLM do Orquestrador, com o padrão marcado.
    pub fn router_models(&self) -> Vec<RouterModel> {
        let default = self.default_router_model();
        self.catalog
            .list_providers()
            .into_iter()
            .filter(|info| info.status == ProviderStatus::Ready)
            .filter_map(|info| Some((self.catalog.find_provider(&info.id)?, info)))
            .flat_map(|(provider, info)| {
                let default = default.clone();
                provider.utility_models().into_iter().filter_map(move |model| {
                    let model_info = info.models.iter().find(|m| m.id == model)?;
                    Some(RouterModel {
                        provider_id: info.id.clone(),
                        provider_name: info.name.clone(),
                        is_default: default.as_ref() == Some(&(info.id.clone(), model.clone())),
                        model,
                        name: model_info.name.clone(),
                        effort_levels: model_info.effort_levels.clone(),
                    })
                })
            })
            .collect()
    }

    /// O padrão: o modelo pequeno do provedor do LLM global (o próprio global, se a conta não tem um pequeno).
    fn default_router_model(&self) -> Option<(String, String)> {
        let global = self.agents.global_model()?;
        let provider = self.catalog.find_provider(&global.provider_id)?;
        let model = provider.utility_model(&global.model).or_else(|| provider.utility_models().into_iter().next())?;
        Some((global.provider_id, model))
    }

    /// O provedor, o modelo e o esforço da escolha: o escolhido nas Configurações, se ainda está entre os pequenos de uma
    /// conta pronta; senão, o padrão. O esforço é o mais próximo que o modelo aceita.
    pub(super) fn router_model(&self, choice: Option<&RouterModelChoice>, effort: Option<&Effort>) -> Result<RouterCall, AppError> {
        let available = self.router_models();
        let chosen = choice.and_then(|choice| available.iter().find(|m| m.provider_id == choice.provider_id && m.model == choice.model));
        let model = chosen.or_else(|| available.iter().find(|m| m.is_default)).ok_or_else(|| AppError::RuleViolated(no_router_model().into()))?;
        let provider = self.catalog.find_provider(&model.provider_id).ok_or_else(|| AppError::RuleViolated(no_router_model().into()))?;
        let effort = effort.and_then(|effort| self.catalog.effort_scale().closest_supported(effort, &model.effort_levels));
        Ok((provider, model.model.clone(), effort))
    }
}
