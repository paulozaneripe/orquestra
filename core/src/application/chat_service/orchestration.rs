//! Chat de fila: leva o pedido pelos agentes da fila, na ordem. O Planejador para a execução até o usuário aprovar o
//! plano (ou a fila aprova sozinha, conforme a aprovação do plano dela); Testador e Revisor dão veredito e uma
//! reprovação devolve a implementação ao Desenvolvedor (até o limite).
//! O Revisor é um painel: os juízes avaliam em paralelo, debatem uma rodada e a maioria decide. Um bloqueio do
//! Desenvolvedor vai para quem a fila escolheu para resolver, que devolve a ele ou para a execução perguntando ao usuário.
//! Com o "Quando der errado" da fila no Orquestrador, é ele quem decide quem refaz a reprovação ou resolve o bloqueio
//! (`recovery`).
//!
//! A conversa fica reservada (`StreamReservation`) enquanto a execução anda, e também ao aprovar, descartar ou ajustar
//! o plano: só um deles mexe na execução por vez, e a execução em memória é a fonte da verdade enquanto anda.
mod recovery;

use super::*;
use crate::application::events::{MessageCreated, RunUpdated};
use crate::application::orchestration_prompt::{orchestration_history, stage_brief, RequestLimits, Speaker, StageContext};
use crate::domain::agent::{AgentCapability, AgentRole};
use crate::domain::orchestration::{
    agent_not_in_run, no_blocker_awaiting, no_developer_blocker, no_failed_run, no_plan_awaiting, no_step_awaiting, nothing_to_deliver,
    run_not_stopped, AfterRecipient, BlockerSignal, PlanSignal, RequestReach, RequestScope, ResultSignal, Run, RunKind, RunStatus, StepKind,
};
use crate::domain::queue::{blocker_resolver, OrchestrationQueue, ResultApproval};
use crate::domain::recovery::Trouble;
use crate::domain::repository::{parse_planned_repositories, BranchChoice, LocalRepository, PlannedRepository, WorkCopyState};

pub(crate) fn no_repository_notice() -> &'static str {
    tr("Não há repositório vinculado a esta tarefa. Não há nada a publicar.", "No repository is linked to this task. There is nothing to publish.")
}

/// Recusa do escopo numa mensagem que não é um pedido novo.
fn scope_needs_new_request() -> &'static str {
    tr(
        "Só um pedido novo escolhe quem atende: esta mensagem responde à decisão que a fila espera (ou vai ao agente escolhido).",
        "Only a new request chooses who handles it: this message answers the decision the queue is waiting for (or goes to the \
         chosen agent).",
    )
}

/// Recusa de mandar a mensagem a um agente que não pode atuar ali (`can_receive`).
fn not_resumable() -> &'static str {
    tr(
        "Esse agente não pode continuar esta execução: com a publicação por confirmar, a vez é do Publicador; \
confirmada, ela não é refeita (o Publicador só recebe a mensagem com volta).",
        "That agent can't continue this run: while publishing awaits confirmation, it's the Publisher's turn; once confirmed, \
publishing is not redone (the Publisher only receives the message with a return).",
    )
}

/// Nome de um agente que saiu da lista depois de entrar na execução.
fn removed_agent_name() -> String {
    tr("Agente removido", "Removed agent").to_string()
}

/// Como terminou a vez de um agente.
enum Turn {
    /// Concluiu; o veredito vem do Testador e do painel do Revisor, o sinal de bloqueio do Desenvolvedor e de quem resolve,
    /// e o do plano, do Planejador. `result` diz se o resultado tem dúvidas para o usuário e `message_id` é a mensagem que o
    /// traz (a resposta, ou a nota do veredito no painel): é ela que o usuário aprova quando a fila para no resultado.
    Done { verdict: Option<Verdict>, blocker: Option<BlockerSignal>, plan: Option<PlanSignal>, result: ResultSignal, message_id: String },
    Cancelled,
    Failed,
}

/// Resposta de um agente pronta para começar: a mensagem já existe (em streaming) e o pedido ao modelo está montado.
struct PreparedReply {
    provider: Arc<dyn LlmProvider>,
    request: ChatRequest,
    /// De quem são as chamadas de ferramenta da resposta (a conversa, a mensagem e o modo de permissão).
    tools: ToolSessionContext,
    step: StepKind,
}

/// Etapas que entregam um resultado que a fila pode parar para o usuário aprovar (`ResultApproval`). As outras têm as
/// paradas delas (plano, bloqueio, publicação) ou não são de um agente (o veredito do painel).
fn has_result_stop(step: StepKind) -> bool {
    matches!(step, StepKind::Implementation | StepKind::Test | StepKind::Contribution | StepKind::JudgeReview | StepKind::JudgeDebate)
}

/// Aprovação do resultado do agente nesta vez, pelo fluxo guardado na execução. Na mensagem com volta (só ele atua e a
/// execução volta a onde estava) e nas etapas sem essa parada, a fila não para.
fn result_approval_of(run: &Run, agent: &AgentProfile, step: StepKind) -> ResultApproval {
    if !has_result_stop(step) || run.return_point.is_some() {
        return ResultApproval::Never;
    }
    run.flow.result_approval_of(&agent.id, agent.role)
}

/// Etapa de cada papel (o Revisor tem as suas, por juiz).
fn step_of(role: AgentRole) -> StepKind {
    match role {
        AgentRole::Planner => StepKind::Plan,
        AgentRole::Developer => StepKind::Implementation,
        AgentRole::Tester => StepKind::Test,
        AgentRole::Reviewer => StepKind::JudgeReview,
        AgentRole::Publisher => StepKind::Delivery,
        AgentRole::General | AgentRole::Custom => StepKind::Contribution,
    }
}

/// Aviso da fila com agentes sem LLM (a tela mostra o mesmo texto antes de enviar, em `queueModelsMissingMessage`): os que
/// usam o global pedem o global; os de LLM específico (que saiu do catálogo), pelo nome.
fn missing_queue_models_message(agents: &[&AgentProfile]) -> String {
    let needs_global = agents.iter().any(|a| a.uses_global_model);
    let names: Vec<&str> = agents.iter().filter(|a| !a.uses_global_model).map(|a| a.name.as_str()).collect();
    match locale() {
        Locale::PtBr => {
            let specific = match names.as_slice() {
                [] => None,
                [single] => Some(format!("do agente {single}")),
                [rest @ .., last] => Some(format!("dos agentes {} e {last}", rest.join(", "))),
            };
            match (needs_global, specific) {
                (true, None) => "Defina o LLM global dos agentes para usar esta fila.".into(),
                (true, Some(specific)) => format!("Defina o LLM global dos agentes e o LLM {specific} para usar esta fila."),
                (false, Some(specific)) => format!("Defina o LLM {specific} para usar esta fila."),
                (false, None) => String::new(),
            }
        }
        Locale::En => {
            let specific = match names.as_slice() {
                [] => None,
                [single] => Some(format!("of agent {single}")),
                [rest @ .., last] => Some(format!("of agents {} and {last}", rest.join(", "))),
            };
            match (needs_global, specific) {
                (true, None) => "Set the agents' global LLM to use this queue.".into(),
                (true, Some(specific)) => format!("Set the agents' global LLM and the LLM {specific} to use this queue."),
                (false, Some(specific)) => format!("Set the LLM {specific} to use this queue."),
                (false, None) => String::new(),
            }
        }
    }
}

impl ChatService {
    /// Registra o pedido na conversa de fila e põe a execução para andar. Com um plano esperando aprovação, a mensagem é
    /// um ajuste: o Planejador refaz. Com um bloqueio esperando o usuário, é a resposta: quem resolve volta a atuar. Para
    /// um agente escolhido, a execução parada retoma nele. Senão começa uma execução nova com a fila atual (e todo o
    /// histórico como contexto).
    pub(super) fn send_to_queue(
        &self,
        mut conversation: Conversation,
        reservation: StreamReservation,
        mut command: SendMessageCommand,
        content: String,
        attachment_ids: Vec<String>,
    ) -> Result<SendReceipt, AppError> {
        // A retomada de uma tarefa parcial pode não conter todos os agentes seguintes.
        // Para uma continuação explícita depois da conclusão, use a fila e as paradas atuais.
        if command.direct_mention && command.after_recipient == AfterRecipient::FollowQueue && command.scope.is_none()
            && conversation.run.as_ref().is_some_and(|r| r.kind == RunKind::Task && matches!(r.status, RunStatus::Approved | RunStatus::Completed))
        {
            if let Some(id) = command.resume_agent_id.as_ref().filter(|id| !self.is_publisher(id)) {
                command.scope = Some(RequestScope { agent_id: id.clone(), reach: RequestReach::FromAgent, follow_to_end: false });
                command.resume_agent_id = None;
            }
        }
        if let Some(scope) = &mut command.scope {
            scope.follow_to_end = command.direct_mention && scope.reach == RequestReach::FromAgent && !command.read_only;
        }
        // "Só ele" na tarefa concluída usa a mesma volta do @, mantendo a nota da escolha automática.
        if !command.read_only && command.resume_agent_id.is_none() {
            if let Some(scope) = command.scope.as_ref().filter(|s| s.reach == RequestReach::OnlyAgent) {
                if conversation.run.as_ref().is_some_and(|run| run.kind == RunKind::Task && !run.read_only
                    && matches!(run.status, RunStatus::Approved | RunStatus::Completed)
                    && run.agent_ids.contains(&scope.agent_id))
                    && self.queue_of(&conversation)?.agent_ids.contains(&scope.agent_id)
                {
                    command.resume_agent_id = Some(scope.agent_id.clone());
                    command.after_recipient = AfterRecipient::ReturnToPrevious;
                    command.scope = None;
                }
            }
        }
        // Mensagem para um agente escolhido com a execução parada: ela retoma nele, com a mensagem como contexto.
        let resumed = match command.resume_agent_id.as_deref() {
            Some(agent_id) => Some(self.redirect_run(&conversation, Some(agent_id), command.after_recipient)?),
            None => None,
        };
        let waiting = resumed.clone().or_else(|| conversation.run.clone().filter(Run::is_waiting_for_user));
        // O escopo é de um pedido novo: com uma decisão esperando (ou a mensagem a um agente da execução parada), a
        // mensagem já tem para onde ir.
        if (command.scope.is_some() || command.read_only) && waiting.is_some() {
            return Err(AppError::RuleViolated(scope_needs_new_request().into()));
        }
        // A execução que espera (ou que retoma) continua com os agentes dela; uma nova usa a fila atual, ou a fatia dela
        // que o pedido escolheu.
        let (agent_ids, queue) = match &waiting {
            Some(run) => (run.agent_ids.clone(), None),
            None => {
                let queue = self.queue_of(&conversation)?;
                let mut ids = self.new_request_agent_ids(&conversation, &queue, command.scope.as_ref(), command.direct_mention || command.read_only)?;
                // Mesmo um cliente que envie a consulta sem escopo não dispara a fila inteira.
                if command.read_only && command.scope.is_none() {
                    ids.truncate(1);
                }
                (ids, Some(queue))
            }
        };
        let agents = match waiting.as_ref().filter(|run| run.return_point.is_some()).and_then(Run::current_agent_id) {
            Some(id) => self.ready_agents(&[id.to_owned()])?,
            None => self.ready_agents(&agent_ids)?,
        };
        // Quem o usuário escolheu para resolver o bloqueio pode estar fora do pedido (o Publicador...): também lê a mensagem.
        let guest_resolver = waiting.as_ref().and_then(|run| run.chosen_resolver_id.clone()).filter(|id| !agent_ids.contains(id));
        let readers = match guest_resolver {
            Some(id) => [agents.clone(), self.ready_agents(&[id])?].concat(),
            None => agents.clone(),
        };

        let attachments = self.attachments.pending(&attachment_ids).map_err(AppError::InvalidParams)?;
        check_message_attachments(&attachments).map_err(AppError::RuleViolated)?;
        // Todos os agentes leem o pedido: o anexo precisa ser legível por cada provedor da fila.
        for model in readers.iter().flat_map(|a| &a.models) {
            let (provider, _) = self.resolve_usable_model(&model.provider_id, &model.model)?;
            if let Some(refused) = attachments.iter().find(|a| !provider.accepts_attachment(a.kind)) {
                let (provider_name, kind, name) = (provider.info().name, refused.kind.label(), &refused.name);
                return Err(AppError::RuleViolated(match locale() {
                    Locale::PtBr => {
                        format!("{provider_name} (usado por um agente da fila) não lê {kind} ({name}). Remova o anexo ou troque o LLM do agente.")
                    }
                    Locale::En => format!(
                        "{provider_name} (used by an agent of the queue) can't read this {kind} ({name}). Remove the attachment or change the \
                         agent's LLM."
                    ),
                }));
            }
        }

        let run = match waiting {
            Some(run) if run.status == RunStatus::Running => run,
            Some(mut run) if run.status == RunStatus::AwaitingBlockerAnswer => {
                run.answer_blocker().map_err(AppError::RuleViolated)?;
                run
            }
            // Com um resultado esperando aprovação, a mensagem é um ajuste: o agente dele refaz.
            Some(mut run) if run.status == RunStatus::AwaitingStepApproval => {
                run.adjust_step().map_err(AppError::RuleViolated)?;
                run
            }
            // Com um problema esperando a decisão, a mensagem orienta quem refaz (o sugerido, ou o de sempre).
            Some(mut run) if run.status == RunStatus::AwaitingRecovery => {
                let target = self.recovery_target_of_message(&run)?;
                self.apply_recovery_target(&conversation, &mut run, &target)?;
                run
            }
            Some(mut run) => {
                // Sem o Planejador, o ajuste não teria quem refizesse o plano (e a fila seguiria como se aprovado).
                let planner_index = run
                    .agent_ids
                    .iter()
                    .position(|id| agents.iter().any(|a| a.id == *id && a.role == AgentRole::Planner))
                    .ok_or_else(|| {
                        AppError::RuleViolated(
                            tr("O Planejador saiu da fila: aprove ou descarte este plano.", "The Planner left the queue: approve or discard this plan.")
                                .into(),
                        )
                    })?;
                run.replan(planner_index);
                run
            }
            // Continua nos repositórios e branches da execução anterior (o Planejador pode trocar).
            None => {
                let follows = command.scope.as_ref().is_some_and(|scope| scope.follow_to_end);
                let mut run = Run::continuing(agent_ids.clone(), conversation.run.as_ref());
                if let Some(previous) = conversation.run.as_ref().filter(|r| follows && r.kind == RunKind::Task
                    && matches!(r.status, RunStatus::Approved | RunStatus::Completed) && !r.read_only)
                {
                    if agents[0].role.acts_only_on_publish() && previous.can_deliver() {
                        // A tarefa está pronta. A parada da publicação decide entre aguardar o botão e abrir a entrega.
                        run.agent_ids = previous.agent_ids.clone();
                        run.next_index = run.agent_ids.len();
                    } else if previous.agent_ids.ends_with(&agent_ids) {
                        // As etapas anteriores já concluídas continuam visíveis e não são repetidas.
                        run.agent_ids = previous.agent_ids.clone();
                        run.next_index = run.agent_ids.len() - agent_ids.len();
                    }
                }
                // "@Agente ... siga a fila" pode publicar o trabalho anterior, mesmo começando nos testes ou na revisão.
                let has_developer = agents.iter().any(|agent| agent.role == AgentRole::Developer);
                run.publishes = queue.as_ref().is_some_and(|queue| self.has_publisher(queue))
                    && !command.read_only
                    && (command.scope.as_ref().is_none_or(|scope| scope.follow_to_end) || has_developer);
                run.scope = command.scope.clone();
                run.read_only = command.read_only;
                // As paradas da fila valem como estão agora durante toda a execução (editar a fila vale para a próxima).
                run.flow = queue.as_ref().map(|queue| queue.flow.clone()).unwrap_or_default();
                run.blocker_resolver_id = queue.and(blocker_resolver(&agents)).map(|a| a.id.clone());
                run.orchestrator = command.orchestrator.clone();
                run
            }
        };
        let mut user_message = Message::user(content).with_attachments(attachments);
        user_message.routing = command.routing.clone();
        let receipt = SendReceipt { conversation_id: conversation.id.clone(), user_message_id: user_message.id.clone(), assistant_message_id: None };

        // O modelo da conversa é o do primeiro agente: é com ele que o título é gerado.
        let first_model = self.catalog.canonical_ref(&agents[0].models[0]);
        conversation.provider_id = first_model.provider_id;
        conversation.model = first_model.model;
        conversation.effort = first_model.effort;
        conversation.permission_mode = command.permission_mode;
        conversation.push_message(user_message.clone());
        // Uma consulta sobre uma tarefa existente não substitui a execução salva, nem durante o streaming.
        let previous = conversation.run.clone().filter(|_| command.read_only);
        if previous.is_none() {
            conversation.run = Some(run.clone());
        }

        self.repository.save(&conversation).map_err(AppError::Internal)?;
        self.events.publish(CoreEvent::ConversationUpdated(conversation.summary()));
        // O pedido chega à interface antes das respostas dos agentes (a confirmação do envio pode chegar depois delas).
        self.events.publish(CoreEvent::MessageCreated(MessageCreated { conversation_id: conversation.id.clone(), message: user_message }));
        if let Some(saved) = previous {
            self.spawn_consultation(reservation, conversation, saved, agents);
        } else {
            self.publish_run(&conversation.id, &run);
            self.spawn_run(reservation, run);
        }
        Ok(receipt)
    }

    /// Responde pelo histórico, sem abrir cópias, interpretar sinais de etapa ou iniciar publicação.
    fn spawn_consultation(&self, reservation: StreamReservation, conversation: Conversation, saved: Run, agents: Vec<AgentProfile>) {
        let service = self.clone();
        tokio::spawn(async move {
            let id = &conversation.id;
            for agent in agents {
                if reservation.cancel.is_cancelled() {
                    break;
                }
                let mut display = saved.clone();
                display.return_point = Some(crate::domain::orchestration::ReturnPoint { next_index: saved.next_index, status: saved.status });
                display.next_index = display.agent_ids.iter().position(|id| id == &agent.id).unwrap_or_else(|| {
                    display.agent_ids.push(agent.id.clone());
                    display.agent_ids.len() - 1
                });
                display.status = RunStatus::Running;
                display.has_open_blocker = false;
                display.read_only = true;
                service.publish_run(id, &display);
                let turn = service.agent_turn(&conversation, &display, &agent, StepKind::Contribution, &reservation.cancel).await;
                if !matches!(turn, Turn::Done { .. }) {
                    break;
                }
            }
            drop(reservation);
            service.publish_run(id, &saved);
        });
    }

    /// Plano aprovado, com as branches que o usuário escolheu no cartão: a execução segue do agente depois do Planejador
    /// (que abre as cópias isoladas).
    pub async fn approve_plan(&self, conversation_id: &str, choices: &[BranchChoice]) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        let mut run = self.run_awaiting_plan(conversation_id)?;
        // Um agente pode ter perdido o LLM enquanto o plano esperava.
        self.ready_agents(&run.agent_ids)?;
        run.choose_branches(choices).map_err(AppError::RuleViolated)?;
        self.ready_plan_repositories(&mut run).await?;
        run.approve_plan().map_err(AppError::RuleViolated)?;
        self.save_run(conversation_id, &run)?;
        self.spawn_run(reservation, run.clone());
        Ok(run)
    }

    /// Pasta local de cada repositório do plano, conferindo que todos estão prontos para a cópia isolada. Enquanto o plano
    /// esperava, o usuário pode ter clonado o projeto ou indicado uma pasta raiz.
    async fn ready_plan_repositories(&self, run: &mut Run) -> Result<(), AppError> {
        if let Some(repositories) = &self.repositories {
            if run.repositories.iter().any(|repository| repository.needs_clone) {
                repositories.rescan().await;
            }
            for repository in &mut run.repositories {
                repositories.locate(repository).await;
            }
        }
        run.repositories.iter().try_for_each(|repository| repository.check_ready().map_err(AppError::RuleViolated))
    }

    /// Plano aprovado pela fila, sem o usuário (`PlanApproval`), nos repositórios e branches que o Planejador declarou. Se
    /// algum não estiver pronto, o plano fica esperando o usuário, com o motivo numa nota.
    async fn approve_plan_by_queue(&self, conversation_id: &str, run: &mut Run, planner: &AgentProfile) {
        let approved = match self.ready_plan_repositories(run).await {
            Ok(()) => run.approve_plan().map_err(AppError::RuleViolated),
            Err(error) => Err(error),
        };
        if let Err(error) = approved {
            let note = match locale() {
                Locale::PtBr => format!("A fila não aprovou o plano sozinha: {error} Resolva e aprove o plano."),
                Locale::En => format!("The queue didn't approve the plan by itself: {error} Fix it and approve the plan."),
            };
            self.post_note(conversation_id, Message::agent_note(&planner.id, &run.id, StepKind::Plan, note, None));
        }
    }

    /// "Continuar" depois de uma falha (por exemplo, com o LLM do agente trocado): o agente que falhou atua de novo, com o
    /// contexto que a execução já tem, sem voltar ao início da fila. Se ele atuava numa mensagem com volta, ainda volta.
    pub fn resume(&self, conversation_id: &str) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        let conversation =
            self.repository.get(conversation_id).map_err(AppError::Internal)?.ok_or_else(|| conversation_not_found(conversation_id))?;
        let failed = conversation.run.as_ref().filter(|run| run.status == RunStatus::Failed).ok_or_else(|| AppError::RuleViolated(no_failed_run().into()))?;
        // Falhou quem o usuário escolheu para resolver o bloqueio: ele tenta de novo, com o bloqueio ainda aberto.
        if let Some(resolver_id) = failed.chosen_resolver_id.clone().filter(|_| failed.has_open_blocker) {
            self.ready_agents(&[resolver_id])?;
            let mut run = failed.clone();
            run.retry_chosen_resolution().map_err(AppError::RuleViolated)?;
            self.save_run(conversation_id, &run)?;
            self.spawn_run(reservation, run.clone());
            return Ok(run);
        }
        let after = if failed.return_point.is_some() { AfterRecipient::ReturnToPrevious } else { AfterRecipient::FollowQueue };
        let run = self.redirect_run(&conversation, None, after)?;
        self.save_run(conversation_id, &run)?;
        self.spawn_run(reservation, run.clone());
        Ok(run)
    }

    /// A execução parada, pronta para retomar no agente escolhido (`None`: o da vez, que falhou), com quem vai atuar pronto.
    fn redirect_run(&self, conversation: &Conversation, agent_id: Option<&str>, after: AfterRecipient) -> Result<Run, AppError> {
        let latest = conversation.run.clone().filter(Run::is_stopped).ok_or_else(|| AppError::RuleViolated(run_not_stopped().into()))?;
        let mut latest = self.with_current_after_publication(conversation, latest);
        if after == AfterRecipient::ResolveBlocker {
            let agent_id = agent_id.ok_or_else(|| AppError::RuleViolated(not_resumable().into()))?;
            return self.blocker_resolution_run(conversation, latest, agent_id);
        }
        // Tarefa pronta para publicar, esperando o Publicar: a mensagem ao Publicador, seguindo a fila, é a publicação com o
        // pedido dela (e quem vem depois dele atua com o MR confirmado, como no botão).
        let is_to_publisher = agent_id.is_some_and(|id| self.is_publisher(id));
        // Sem repositório a conversa com o Publicador não abre uma entrega nem muda a aprovação anterior.
        let after = if is_to_publisher && latest.kind == RunKind::Task && latest.repositories.is_empty()
            && matches!(latest.status, RunStatus::Approved | RunStatus::Completed) {
            // O aviso final não faz parte da lista de retomada. Inclua o Publicador apenas durante a chamada.
            if let Some(id) = agent_id.filter(|id| !latest.agent_ids.iter().any(|agent| agent == id)) {
                if !latest.publishes || !self.queue_of(conversation)?.agent_ids.iter().any(|agent| agent == id) {
                    return Err(AppError::RuleViolated(agent_not_in_run().into()));
                }
                latest.agent_ids.push(id.to_owned());
            }
            AfterRecipient::ReturnToPrevious
        } else { after };
        if after == AfterRecipient::FollowQueue && is_to_publisher && latest.kind == RunKind::Task && latest.can_deliver() {
            return self.delivery_run(conversation, &latest);
        }
        // Um agente que não está no pedido (o Publicador ou quem vem depois dele) recebe sobre a publicação anterior, se o
        // pedido parou antes de mudar algo.
        let mut run = match agent_id {
            Some(agent_id) if !latest.agent_ids.iter().any(|id| id == agent_id) => {
                self.reopened_publication(conversation, &latest, agent_id)?
            }
            _ => latest,
        };
        let index = match agent_id {
            Some(agent_id) => run.agent_ids.iter().position(|id| id == agent_id).ok_or_else(|| AppError::RuleViolated(agent_not_in_run().into()))?,
            None => run.next_index,
        };
        if !self.can_receive(&run, index, after) {
            return Err(AppError::RuleViolated(not_resumable().into()));
        }
        if after == AfterRecipient::FollowQueue {
            if let Some(task) = self.revision_task(conversation, &run, index)? {
                return Ok(task);
            }
        }
        // Com volta, só ele atua; seguindo a fila, também os seguintes.
        let acting = match after {
            AfterRecipient::ReturnToPrevious | AfterRecipient::ResolveBlocker => &run.agent_ids[index..=index],
            AfterRecipient::FollowQueue => &run.agent_ids[index..],
        };
        self.ready_agents(acting)?;
        run.redirect_to(index, after).map_err(AppError::RuleViolated)?;
        Ok(run)
    }

    /// Uma retomada que passa pela implementação abre outro ciclo, preservando a entrega confirmada.
    /// Repetir só os testes ou a revisão não autoriza outra publicação.
    fn revision_task(&self, conversation: &Conversation, published: &Run, index: usize) -> Result<Option<Run>, AppError> {
        if published.kind != RunKind::Delivery || !published.is_published || published.read_only || published.repositories.is_empty() {
            return Ok(None);
        }
        let Some(developer) = self.developer_index(published) else { return Ok(None) };
        if index > developer || published.agent_ids[..=developer].iter().any(|id| self.is_publisher(id)) {
            return Ok(None);
        }
        let queue = self.queue_of(conversation)?;
        let ids = self.request_agent_ids(&queue);
        let start = ids.iter().position(|id| id == &published.agent_ids[index])
            .ok_or_else(|| AppError::RuleViolated(agent_not_in_run().into()))?;
        let agents = self.ready_agents(&ids)?;
        if !agents[start..].iter().any(|agent| agent.role == AgentRole::Developer) {
            return Ok(None);
        }
        let mut task = Run::continuing(ids, Some(published));
        task.next_index = start;
        task.publishes = self.has_publisher(&queue);
        task.flow = queue.flow;
        task.blocker_resolver_id = blocker_resolver(&agents).map(|agent| agent.id.clone());
        task.orchestrator = published.orchestrator.clone();
        if let Some(publication) = &mut task.previous_publication {
            publication.revising = true;
        }
        for (repo, previous) in task.repositories.iter_mut().zip(&published.repositories) {
            if previous.copy_state == WorkCopyState::Open {
                *repo = previous.clone();
            }
        }
        Ok(Some(task))
    }

    /// Pedido parado num bloqueio do Desenvolvedor: o agente que o usuário escolheu (qualquer um da fila, também o Publicador e
    /// quem vem depois dele; o Desenvolvedor, não) resolve o bloqueio com a mensagem, e o Desenvolvedor retoma depois.
    fn blocker_resolution_run(&self, conversation: &Conversation, mut run: Run, agent_id: &str) -> Result<Run, AppError> {
        let developer = self.developer_index(&run).filter(|_| run.status == RunStatus::Blocked);
        let developer = developer.ok_or_else(|| AppError::RuleViolated(no_developer_blocker().into()))?;
        let index = run.agent_ids.iter().position(|id| id == agent_id);
        let is_in_queue = self.queue_of(conversation).is_ok_and(|queue| queue.agent_ids.iter().any(|id| id == agent_id));
        if index == Some(developer) || (index.is_none() && !is_in_queue) {
            return Err(AppError::RuleViolated(agent_not_in_run().into()));
        }
        self.ready_agents(&[agent_id.to_string()])?;
        run.resolve_blocker_with(agent_id, index).map_err(AppError::RuleViolated)?;
        Ok(run)
    }

    /// A publicação confirmada que veio antes do pedido parado antes de mudar algo, de volta como a execução da conversa,
    /// para uma mensagem ao Publicador ou a um agente depois dele (os do pedido recebem no próprio pedido).
    fn reopened_publication(&self, conversation: &Conversation, latest: &Run, agent_id: &str) -> Result<Run, AppError> {
        let not_in_run = || AppError::RuleViolated(agent_not_in_run().into());
        let publication = latest.previous_publication.as_ref().filter(|_| latest.stopped_before_changes()).ok_or_else(not_in_run)?;
        let published = self.repository.find_run(&conversation.id, &publication.run_id).map_err(AppError::Internal)?;
        let reopened = published.filter(|run| run.is_published).map(|run| run.reopened()).ok_or_else(not_in_run)?;
        let reopened = self.with_current_after_publication(conversation, reopened);
        let publisher = reopened.agent_ids.iter().position(|id| self.is_publisher(id)).ok_or_else(not_in_run)?;
        if !reopened.agent_ids[publisher..].iter().any(|id| id == agent_id) {
            return Err(not_in_run());
        }
        Ok(reopened)
    }

    /// Na publicação confirmada, quem vem depois do Publicador é quem a fila da conversa tem hoje depois dele: um agente
    /// criado ou posto na fila depois de publicar também recebe, e um excluído sai. Sem a fila ou sem o Publicador nela, fica
    /// como estava.
    fn with_current_after_publication(&self, conversation: &Conversation, mut run: Run) -> Run {
        let queue = conversation.queue_id.as_deref().and_then(|id| self.agents.find_queue(id)).filter(|queue| self.has_publisher(queue));
        let publisher = run.agent_ids.iter().position(|id| self.is_publisher(id));
        if let (true, Some(queue), Some(publisher)) = (run.is_published, queue, publisher) {
            run.follow_after_publication(publisher, self.after_publication_agent_ids(&queue));
        }
        run
    }

    fn is_publisher(&self, agent_id: &str) -> bool {
        self.agents.find(agent_id).is_some_and(|agent| agent.role.acts_only_on_publish())
    }

    /// Quem pode receber a mensagem com a execução parada. No pedido, qualquer agente dela, seguindo a fila ou com volta. Na
    /// publicação por confirmar, só o Publicador, seguindo a fila (ele publica de novo). Confirmada, a publicação não é refeita:
    /// o Publicador só recebe com volta (atende ao pedido, como tratar as threads do MR, sem abrir outro MR; veja
    /// `published_follow_up_task`) e, seguindo a fila de um agente antes dele, é pulado (`drive_run`).
    fn can_receive(&self, run: &Run, index: usize, after: AfterRecipient) -> bool {
        let Some(agent_id) = run.agent_ids.get(index) else { return false };
        // A resolução de um bloqueio tem a regra dela (`blocker_resolution_run`).
        if after == AfterRecipient::ResolveBlocker {
            return false;
        }
        if run.kind == RunKind::Task {
            return true;
        }
        let is_publisher = self.agents.find(agent_id).is_some_and(|agent| agent.role.acts_only_on_publish());
        match (run.is_published, after) {
            (true, AfterRecipient::FollowQueue) => !is_publisher,
            (true, AfterRecipient::ReturnToPrevious) => true,
            (false, AfterRecipient::FollowQueue) => is_publisher,
            (false, AfterRecipient::ReturnToPrevious) => false,
            (_, AfterRecipient::ResolveBlocker) => false,
        }
    }

    /// Publicação depois da aprovação, pedida pelo usuário ou começada pela fila (`PublicationMode::starts_by_itself`): o
    /// Publicador faz commit, push, abre o MR de cada repositório e comenta no YouTrack, nas mesmas cópias e branches. É
    /// sempre ele, esteja ou não na fila da conversa.
    pub fn deliver(&self, conversation_id: &str) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        self.start_delivery(reservation, conversation_id)
    }

    /// Começa a publicação com a conversa já reservada (pelo usuário em `deliver`, ou pela execução que acabou de terminar).
    fn start_delivery(&self, reservation: StreamReservation, conversation_id: &str) -> Result<Run, AppError> {
        let conversation = self
            .repository
            .get(conversation_id)
            .map_err(AppError::Internal)?
            .ok_or_else(|| conversation_not_found(conversation_id))?;
        let previous = conversation.run.clone().filter(Run::can_deliver).ok_or_else(|| AppError::RuleViolated(nothing_to_deliver().into()))?;
        let run = self.delivery_run(&conversation, &previous)?;
        self.save_run(conversation_id, &run)?;
        self.spawn_run(reservation, run.clone());
        Ok(run)
    }

    /// A publicação da execução pronta para publicar (`Run::can_deliver`), com o Publicador e quem vem depois dele prontos.
    /// É sempre ele, esteja ou não na fila da conversa.
    fn delivery_run(&self, conversation: &Conversation, previous: &Run) -> Result<Run, AppError> {
        if self.repositories.is_none() {
            return Err(AppError::RuleViolated(
                tr("Os repositórios não estão disponíveis para a publicação.", "The repositories are not available for publishing.").into(),
            ));
        }
        let publisher = self.agents.publisher();
        let after_publication = self.after_publication_agent_ids(&self.queue_of(conversation)?);
        let acting: Vec<String> = std::iter::once(publisher.id.clone()).chain(after_publication.iter().cloned()).collect();
        self.ready_agents(&acting)?;
        Ok(Run::delivering(publisher.id, after_publication, previous))
    }

    /// A tarefa terminou pronta para publicar (`Run::can_deliver`) numa fila que publica sozinha.
    fn publishes_by_itself(&self, run: &Run) -> bool {
        if !run.reaches_publisher() || !run.can_deliver() {
            return false;
        }
        run.flow.publication.starts_by_itself()
    }

    /// Descarta o plano que espera aprovação: a execução termina cancelada e a próxima mensagem começa outra.
    pub fn discard_plan(&self, conversation_id: &str) -> Result<Run, AppError> {
        // Reservada, a conversa não recebe uma aprovação ao mesmo tempo (uma delas recusa).
        let reservation = self.reserve_stream(conversation_id)?;
        let mut run = self.run_awaiting_plan(conversation_id)?;
        run.discard_plan().map_err(AppError::RuleViolated)?;
        let is_saved = self.persist_run(conversation_id, &run)?;
        drop(reservation);
        if is_saved {
            self.publish_run(conversation_id, &run);
        }
        Ok(run)
    }

    /// Resultado aprovado pelo usuário (a mensagem `message_id`, que tem de ser a que a fila espera): a execução segue do
    /// agente seguinte.
    pub fn approve_step(&self, conversation_id: &str, message_id: &str) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        let mut run = self.run_with_status(conversation_id, RunStatus::AwaitingStepApproval, no_step_awaiting())?;
        run.approve_step(message_id).map_err(AppError::RuleViolated)?;
        // Quem vem depois pode ter perdido o LLM enquanto o resultado esperava (depois do último, a execução só termina).
        let remaining = &run.agent_ids[run.next_index.min(run.agent_ids.len())..];
        if !remaining.is_empty() {
            self.ready_agents(remaining)?;
        }
        self.save_run(conversation_id, &run)?;
        self.spawn_run(reservation, run.clone());
        Ok(run)
    }

    /// Encerra a execução parada à espera da aprovação de um resultado: termina cancelada, as cópias sem alterações saem e
    /// a próxima mensagem começa outra.
    pub async fn discard_step(&self, conversation_id: &str) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        let mut run = self.run_with_status(conversation_id, RunStatus::AwaitingStepApproval, no_step_awaiting())?;
        run.discard_step().map_err(AppError::RuleViolated)?;
        self.close_work_copies(&mut run).await;
        let is_saved = self.persist_run(conversation_id, &run)?;
        drop(reservation);
        if is_saved {
            self.publish_run(conversation_id, &run);
        }
        Ok(run)
    }

    /// Encerra a execução parada à espera da resposta sobre um bloqueio: termina cancelada, as cópias sem alterações saem
    /// e a próxima mensagem começa outra.
    pub async fn dismiss_blocker(&self, conversation_id: &str) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        let mut run = self.run_with_status(conversation_id, RunStatus::AwaitingBlockerAnswer, no_blocker_awaiting())?;
        run.dismiss_blocker().map_err(AppError::RuleViolated)?;
        self.close_work_copies(&mut run).await;
        let is_saved = self.persist_run(conversation_id, &run)?;
        drop(reservation);
        if is_saved {
            self.publish_run(conversation_id, &run);
        }
        Ok(run)
    }

    /// Execução da conversa com o plano esperando aprovação.
    fn run_awaiting_plan(&self, conversation_id: &str) -> Result<Run, AppError> {
        self.run_with_status(conversation_id, RunStatus::AwaitingPlanApproval, no_plan_awaiting())
    }

    /// Execução da conversa parada no estado pedido; senão, a recusa dada.
    fn run_with_status(&self, conversation_id: &str, status: RunStatus, refusal: &str) -> Result<Run, AppError> {
        let conversation =
            self.repository.get(conversation_id).map_err(AppError::Internal)?.ok_or_else(|| conversation_not_found(conversation_id))?;
        conversation.run.filter(|run| run.status == status).ok_or_else(|| AppError::RuleViolated(refusal.into()))
    }

    /// Fila atual da conversa.
    pub(super) fn queue_of(&self, conversation: &Conversation) -> Result<OrchestrationQueue, AppError> {
        let queue_id = conversation.queue_id.as_deref().unwrap_or_default();
        self.agents
            .find_queue(queue_id)
            .ok_or_else(|| {
                AppError::RuleViolated(
                    tr(
                        "A fila desta conversa foi excluída. Comece um chat novo com outra fila.",
                        "This conversation's queue was deleted. Start a new chat with another queue.",
                    )
                    .into(),
                )
            })
    }

    /// Quem atua num pedido: os agentes da fila antes do Publicador (ele e quem vem depois só atuam na publicação).
    /// Os agentes de um pedido novo: a parte da fila antes do Publicador ou, com escopo, a fatia que ele escolheu (o
    /// Planejador vai antes de um agente sozinho se a conversa ainda não tem repositórios onde ele trabalhe).
    fn new_request_agent_ids(
        &self,
        conversation: &Conversation,
        queue: &OrchestrationQueue,
        scope: Option<&RequestScope>,
        skip_planner: bool,
    ) -> Result<Vec<String>, AppError> {
        let request = self.request_agent_ids(queue);
        let Some(scope) = scope else { return Ok(request) };
        if self.is_publisher(&scope.agent_id) && queue.agent_ids.contains(&scope.agent_id)
            && (scope.reach == RequestReach::OnlyAgent || scope.follow_to_end)
            && conversation.run.as_ref().is_none_or(|run| run.repositories.is_empty()
                || (scope.follow_to_end && run.kind == RunKind::Task && run.can_deliver()))
        {
            return Ok(vec![scope.agent_id.clone()]);
        }
        let agents: Vec<AgentProfile> = request.iter().filter_map(|id| self.agents.find(id)).collect();
        // Um plano local aprovado também define onde trabalhar. Ao seguir dele em
        // diante, não reinserir o Planejador só porque não há uma cópia Git.
        let has_context = conversation.run.as_ref().is_some_and(|run| {
            !run.repositories.is_empty()
                || (scope.reach == crate::domain::orchestration::RequestReach::FromAgent
                    && run.kind == RunKind::Task
                    && matches!(run.status, RunStatus::Completed | RunStatus::Approved))
        });
        // Uma menção explícita já define o ponto de entrada, inclusive no primeiro pedido sem repositório.
        scope.agents_of(&agents, skip_planner || has_context).map_err(AppError::RuleViolated)
    }

    pub(super) fn request_agent_ids(&self, queue: &OrchestrationQueue) -> Vec<String> {
        queue.agent_ids[..self.publisher_position(queue)].to_vec()
    }

    /// Quem atua depois da publicação confirmada: os agentes que a fila põe depois do Publicador.
    fn after_publication_agent_ids(&self, queue: &OrchestrationQueue) -> Vec<String> {
        queue.agent_ids.iter().skip(self.publisher_position(queue) + 1).filter(|id| self.agents.find(id).is_some()).cloned().collect()
    }

    /// A fila tem o Publicador: o trabalho aprovado pode ser publicado. Sem ele, a fila não publica.
    pub(super) fn has_publisher(&self, queue: &OrchestrationQueue) -> bool {
        self.publisher_position(queue) < queue.agent_ids.len()
    }

    /// Posição do Publicador na fila; sem ele, o fim (todos atuam no pedido).
    fn publisher_position(&self, queue: &OrchestrationQueue) -> usize {
        queue
            .agent_ids
            .iter()
            .position(|id| self.is_publisher(id))
            .unwrap_or(queue.agent_ids.len())
    }

    /// Agentes que existem, todos com LLM e com os provedores conectados: a fila só anda inteira.
    fn ready_agents(&self, agent_ids: &[String]) -> Result<Vec<AgentProfile>, AppError> {
        let agents: Vec<AgentProfile> = agent_ids.iter().filter_map(|id| self.agents.find(id)).collect();
        if agents.is_empty() {
            return Err(AppError::RuleViolated(
                tr("A fila desta conversa não tem mais agentes.", "This conversation's queue has no agents left.").into(),
            ));
        }
        let without_model: Vec<&AgentProfile> = agents.iter().filter(|a| a.models.is_empty()).collect();
        if !without_model.is_empty() {
            return Err(AppError::RuleViolated(missing_queue_models_message(&without_model)));
        }
        for model in agents.iter().flat_map(|a| &a.models) {
            self.resolve_usable_model(&model.provider_id, &model.model)?;
        }
        Ok(agents)
    }

    /// Põe a execução (já gravada como em andamento) para andar com a conversa reservada. No fim grava o estado final,
    /// libera a conversa e só então avisa: quem reage ao `run.updated` já pode enviar ou aprovar. Uma execução que terminou
    /// percorrendo a fila, pronta para publicar, começa a publicação se a fila publica sozinha. Quem põe para andar é o usuário
    /// (enviando, aprovando ou decidindo): as voltas seguidas sem ele contam de novo.
    fn spawn_run(&self, reservation: StreamReservation, mut run: Run) {
        run.attended_by_user();
        let service = self.clone();
        tokio::spawn(async move {
            let conversation_id = reservation.conversation_id.clone();
            // Com volta, a execução só volta ao estado de antes (já aprovada, por exemplo): não é uma aprovação nova.
            let returns_to_previous = run.return_point.is_some();
            let Some(mut run) = service.drive_run(&conversation_id, run, &reservation.cancel).await else { return };
            if returns_to_previous && run.return_point.is_none() && run.kind == RunKind::Task
                && run.publishes && run.repositories.is_empty() && run.agent_ids.last().is_some_and(|id| service.is_publisher(id))
            {
                run.agent_ids.pop();
            }
            if !run.is_waiting_for_user() {
                service.close_work_copies(&mut run).await;
            }
            let saved = service.persist_run(&conversation_id, &run);
            // Parar pedido depois do último agente também impede a publicação sozinha.
            let starts_publication = matches!(saved, Ok(true))
                && !returns_to_previous
                && !reservation.cancel.is_cancelled()
                && service.publishes_by_itself(&run);
            if starts_publication {
                // A conversa continua reservada: nenhuma outra mensagem entra entre a aprovação e a publicação. Se a
                // publicação não começar (o Publicador sem LLM, por exemplo), a reserva sai, o motivo vai numa nota e o
                // botão Publicar continua na conversa.
                if let Err(error) = service.start_delivery(reservation, &conversation_id) {
                    service.publish_run(&conversation_id, &run);
                    let note = match locale() {
                        Locale::PtBr => format!("A publicação não começou sozinha: {error} Use Publicar quando resolver."),
                        Locale::En => format!("Publishing didn't start by itself: {error} Use Publish once it's fixed."),
                    };
                    let publisher = service.agents.publisher();
                    service.post_note(&conversation_id, Message::agent_note(&publisher.id, &run.id, StepKind::Delivery, note, None));
                }
                return;
            }
            drop(reservation);
            match saved {
                Ok(false) => {}
                Ok(true) => service.publish_run(&conversation_id, &run),
                // A interface ainda recebe o fim; no banco a execução fica em andamento e vira cancelada ao reabrir o app.
                Err(error) => {
                    eprintln!("[orquestra-core] estado final da execução não gravado: {error}");
                    service.publish_run(&conversation_id, &run);
                }
            }
        });
    }

    /// Anda a execução agente por agente até parar no plano ou num bloqueio, terminar, ser cancelada ou falhar. Devolve a execução no
    /// estado final, ainda não gravado (quem chamou grava e libera a conversa), ou nada se a conversa foi excluída.
    async fn drive_run(&self, conversation_id: &str, mut run: Run, cancel: &CancelSignal) -> Option<Run> {
        loop {
            // Terminar vem antes do cancelamento: um pedido de parar depois do último agente não desfaz a execução.
            let Some(agent_id) = run.current_agent_id().map(str::to_string) else {
                // Última etapa de uma tarefa sem projeto. Não abre uma entrega nem tenta confirmar MR.
                if run.reaches_publisher() && run.repositories.is_empty() && !cancel.is_cancelled()
                    && !run.agent_ids.iter().any(|id| self.is_publisher(id))
                {
                    let publisher = self.agents.publisher();
                    // O aviso não muda os destinatários de uma retomada nem inicia uma publicação.
                    let turn = match self.repository.get(conversation_id) {
                        Ok(Some(conversation)) if !publisher.models.is_empty() =>
                            self.agent_turn(&conversation, &run, &publisher, StepKind::Delivery, cancel).await,
                        Ok(None) => return None,
                        _ => Turn::Failed,
                    };
                    match turn {
                        Turn::Cancelled => { run.cancel(); return Some(run); }
                        Turn::Failed => self.post_note(conversation_id, Message::agent_note(&publisher.id, &run.id,
                            StepKind::Delivery, no_repository_notice().into(), None)),
                        Turn::Done { .. } => {}
                    }
                }
                let had_verification = run.agent_ids.iter().filter_map(|id| self.agents.find(id)).any(|a| matches!(a.role, AgentRole::Tester | AgentRole::Reviewer));
                run.complete(!run.read_only && had_verification);
                return Some(run);
            };
            if cancel.is_cancelled() {
                run.cancel();
                return Some(run);
            }
            // Agente excluído depois do início: a execução segue sem ele (ou, numa mensagem com volta, volta).
            let Some(agent) = self.agents.find(&agent_id) else {
                // Quem o usuário escolheu para resolver o bloqueio saiu: o pedido volta a parar no bloqueio.
                if run.has_open_blocker && run.chosen_resolver_id.as_deref() == Some(agent_id.as_str()) {
                    run.drop_chosen_resolver();
                    return Some(run);
                }
                if run.return_from_recipient() {
                    return Some(run);
                }
                run.advance();
                self.save_step(conversation_id, &mut run);
                if run.status != RunStatus::Running {
                    return Some(run);
                }
                continue;
            };
            // Publicação já confirmada: seguindo a fila de um agente antes dela, o Publicador não publica de novo (com volta,
            // é ele quem recebeu a mensagem e atua).
            if run.is_published && agent.role.acts_only_on_publish() && run.return_point.is_none() {
                run.advance();
                self.save_step(conversation_id, &mut run);
                if run.status != RunStatus::Running {
                    return Some(run);
                }
                continue;
            }
            // O LLM do agente pode ter sido removido depois que a execução começou.
            if agent.models.is_empty() {
                let note = match locale() {
                    Locale::PtBr => format!("O agente {} ficou sem LLM durante a execução. Defina o LLM dele e envie o pedido de novo.", agent.name),
                    Locale::En => format!("The {} agent lost its LLM during the run. Set its LLM and send the request again.", agent.name),
                };
                self.post_note(conversation_id, Message::agent_note(&agent.id, &run.id, step_of(agent.role), note, None));
                run.fail();
                return Some(run);
            }
            // Os agentes depois do Planejador trabalham nas cópias isoladas: abertas uma vez, antes do primeiro deles.
            if !run.read_only && run.has_pending_copies() && !self.planner_ahead(&run) {
                if let Err(error) = self.open_work_copies(&mut run).await {
                    self.post_note(conversation_id, Message::agent_note(&agent.id, &run.id, step_of(agent.role), error, None));
                    run.fail();
                    return Some(run);
                }
                self.save_step(conversation_id, &mut run);
                if run.status != RunStatus::Running {
                    return Some(run);
                }
            }
            let conversation = match self.repository.get(conversation_id) {
                Ok(Some(conversation)) => conversation,
                Ok(None) => return None,
                Err(error) => {
                    eprintln!("[orquestra-core] execução da fila sem acesso ao histórico: {error}");
                    run.fail();
                    return Some(run);
                }
            };

            // Primeira consulta da conversa ou retomada de uma consulta que falhou.
            let step = if run.read_only { StepKind::Contribution } else { run.step_for(&agent.id, step_of(agent.role)) };
            let turn = match step {
                StepKind::JudgeReview => self.judge_panel(&conversation, &run, &agent, cancel).await,
                step => self.agent_turn(&conversation, &run, &agent, step, cancel).await,
            };
            // Mensagem com volta: só o escolhido atua, sem seguir o veredito, o plano ou o bloqueio dele, e a execução volta a
            // onde estava. Parado, também volta; numa falha fica nele, para continuar (e ainda voltar).
            if !matches!(turn, Turn::Failed) && run.return_from_recipient() {
                return Some(run);
            }
            let waits_for_user = matches!(step, StepKind::Plan | StepKind::BlockerResolution);
            match turn {
                Turn::Cancelled => run.cancel(),
                Turn::Failed => run.fail(),
                Turn::Done { .. } if run.read_only => run.advance(),
                // Parar pedido enquanto o plano (ou a resolução de um bloqueio) terminava: a execução não fica esperando o usuário.
                Turn::Done { .. } if waits_for_user && cancel.is_cancelled() => run.cancel(),
                Turn::Done { blocker: Some(BlockerSignal::Resolved), .. } if step == StepKind::BlockerResolution => {
                    self.take_resolution_repositories(conversation_id, &mut run, &agent).await;
                    run.resume_after_blocker(self.developer_index(&run));
                }
                Turn::Done { .. } if step == StepKind::BlockerResolution => run.wait_for_blocker_answer(),
                // "Quando der errado": o Orquestrador decide quem resolve ou refaz (ou a fila espera o usuário).
                Turn::Done { blocker: Some(BlockerSignal::Found), message_id, .. } => {
                    self.recover(conversation_id, &mut run, Trouble::Blocked, &agent, step, &message_id, cancel).await
                }
                Turn::Done { plan, .. } if step == StepKind::Plan => {
                    let has_readable_repositories = self.take_planned_repositories(conversation_id, &mut run, &agent).await;
                    run.wait_for_plan_approval();
                    let signal = plan.unwrap_or(PlanSignal::Doubts);
                    if has_readable_repositories && run.flow.plan_approval.approves_by_itself(signal) {
                        self.approve_plan_by_queue(conversation_id, &mut run, &agent).await;
                    }
                }
                Turn::Done { verdict: Some(Verdict::Rejected), message_id, .. } => {
                    self.recover(conversation_id, &mut run, Trouble::Rejected, &agent, step, &message_id, cancel).await
                }
                // Quem vem depois do Publicador só atua com a publicação confirmada no GitLab.
                Turn::Done { .. } if step == StepKind::Delivery && run.kind == RunKind::Task => run.advance(),
                Turn::Done { .. } if step == StepKind::Delivery => self.confirm_publication(conversation_id, &mut run, &agent).await,
                // A fila para para o usuário aprovar o resultado (do Testador e do Revisor, só aprovado: a reprovação é
                // tratada acima). Parar pedido enquanto ele terminava: a execução não fica esperando.
                Turn::Done { result, message_id, .. } if !result_approval_of(&run, &agent, step).approves_by_itself(result) => {
                    if cancel.is_cancelled() {
                        run.cancel();
                    } else {
                        run.wait_for_step_approval(&agent.id, &message_id);
                    }
                }
                Turn::Done { .. } => run.advance(),
            }
            if run.status != RunStatus::Running {
                return Some(run);
            }
            self.save_step(conversation_id, &mut run);
            if run.status != RunStatus::Running {
                return Some(run);
            }
        }
    }

    /// Posição do Desenvolvedor na execução (para onde voltam as reprovações e os bloqueios resolvidos).
    fn developer_index(&self, run: &Run) -> Option<usize> {
        run.agent_ids.iter().position(|id| self.agents.find(id).is_some_and(|a| a.role == AgentRole::Developer))
    }

    /// O Planejador ainda vai atuar nesta passagem (os agentes antes dele não abrem as cópias: o plano pode trocar os
    /// repositórios).
    fn planner_ahead(&self, run: &Run) -> bool {
        run.agent_ids.iter().skip(run.next_index).any(|id| self.agents.find(id).is_some_and(|agent| agent.role == AgentRole::Planner))
    }

    /// Repositórios que o Planejador declarou no plano (o bloco ```repositories), com a pasta local de cada um. Sem o bloco
    /// ficam os que a execução já tinha (os da anterior, para continuar na mesma branch). Devolve falso se o bloco veio
    /// ilegível (a nota pede um ajuste, e o plano espera o usuário mesmo que a fila aprove sozinha).
    async fn take_planned_repositories(&self, conversation_id: &str, run: &mut Run, planner: &AgentProfile) -> bool {
        let Some(repositories) = &self.repositories else { return true };
        let Ok(Some(conversation)) = self.repository.get(conversation_id) else { return true };
        let plan = conversation.messages.iter().rev().find(|message| {
            message.run_id.as_deref() == Some(run.id.as_str()) && message.step == Some(StepKind::Plan) && message.status == MessageStatus::Complete
        });
        let Some(plan) = plan else { return true };
        match parse_planned_repositories(&plan.content) {
            None => true,
            // Um plano novo depois do trabalho começado (a fila voltou ao Planejador): as cópias abertas ficam como estão,
            // com o trabalho feito; só se acrescenta o que falta.
            Some(Ok(planned)) if run.previous_publication.as_ref().is_some_and(|p| p.revising)
                || run.repositories.iter().any(|repository| repository.copy_state != WorkCopyState::Pending) => {
                let is_new = |planned: &PlannedRepository| !run.repositories.iter().any(|current| current.is_project(&planned.project));
                let missing: Vec<_> = planned.into_iter().filter(is_new).collect();
                run.repositories.extend(repositories.plan_repositories(missing).await);
                true
            }
            Some(Ok(planned)) => {
                run.repositories = repositories.plan_repositories(planned).await;
                true
            }
            Some(Err(error)) => {
                let note = match locale() {
                    Locale::PtBr => format!("Os repositórios do plano não foram lidos: {error}. Peça um ajuste para o Planejador corrigir o bloco."),
                    Locale::En => format!("The plan's repositories could not be read: {error}. Ask for an adjustment so the Planner fixes the block."),
                };
                self.post_note(conversation_id, Message::agent_note(&planner.id, &run.id, StepKind::Plan, note, None));
                false
            }
        }
    }

    /// Repositório novo na resolução de um bloqueio (o bloco ```repositories dela, ex.: o escopo ampliado para outro projeto):
    /// entra na execução e a cópia dele abre antes de o Desenvolvedor retomar. Os que a execução já tem ficam como estão (as
    /// cópias abertas, com o trabalho feito); só se acrescenta o que falta.
    async fn take_resolution_repositories(&self, conversation_id: &str, run: &mut Run, resolver: &AgentProfile) {
        let Some(repositories) = &self.repositories else { return };
        let Ok(Some(conversation)) = self.repository.get(conversation_id) else { return };
        let resolution = conversation.messages.iter().rev().find(|message| {
            message.run_id.as_deref() == Some(run.id.as_str())
                && message.step == Some(StepKind::BlockerResolution)
                && message.status == MessageStatus::Complete
        });
        let Some(resolution) = resolution else { return };
        match parse_planned_repositories(&resolution.content) {
            None => {}
            Some(Ok(planned)) => {
                let is_new = |planned: &PlannedRepository| !run.repositories.iter().any(|current| current.project == planned.project);
                let missing: Vec<_> = planned.into_iter().filter(is_new).collect();
                run.repositories.extend(repositories.plan_repositories(missing).await);
            }
            Some(Err(error)) => {
                let note = match locale() {
                    Locale::PtBr => {
                        format!("Os repositórios da resolução não foram lidos: {error}. O Desenvolvedor segue só com os que a tarefa já tinha.")
                    }
                    Locale::En => {
                        format!("The resolution's repositories could not be read: {error}. The Developer carries on with the task's current ones.")
                    }
                };
                self.post_note(conversation_id, Message::agent_note(&resolver.id, &run.id, StepKind::BlockerResolution, note, None));
            }
        }
    }

    /// Abre a cópia isolada de cada repositório da execução (clonando o projeto se preciso).
    async fn open_work_copies(&self, run: &mut Run) -> Result<(), String> {
        let repositories = self
            .repositories
            .as_ref()
            .ok_or_else(|| tr("Os repositórios não estão disponíveis nesta execução.", "The repositories are not available in this run.").to_string())?;
        let run_id = run.id.clone();
        for repository in run.repositories.iter_mut().filter(|repository| repository.copy_state == WorkCopyState::Pending) {
            if let Err(error) = repositories.open_copy(repository, &run_id).await {
                return Err(match locale() {
                    Locale::PtBr => format!("A cópia isolada do projeto {} não foi aberta: {error}", repository.project),
                    Locale::En => format!("The isolated copy of project {} could not be opened: {error}", repository.project),
                });
            }
        }
        Ok(())
    }

    /// Conferência logo depois do Publicador: ele pode terminar sem abrir o MR (a CLI negou, o push falhou...). Com MR
    /// aberto ou aceito em cada branch (ou sem o GitLab para conferir), a publicação fica confirmada e a vez passa a quem
    /// vem depois dele; senão ela falha, com o motivo numa nota, e a conversa volta a oferecer "Publicar de novo".
    async fn confirm_publication(&self, conversation_id: &str, run: &mut Run, publisher: &AgentProfile) {
        let missing = match &self.merge_requests {
            Some(merge_requests) => merge_requests.undelivered(&run.repositories).await,
            None => Vec::new(),
        };
        if missing.is_empty() {
            run.confirm_publication();
            return;
        }
        let reasons: Vec<String> = missing.iter().map(|reason| format!("- {reason}")).collect();
        let note = match locale() {
            Locale::PtBr => format!(
                "Não foi possível confirmar a publicação.\n\n{}\n\nUse \"Publicar de novo\" para tentar outra vez.",
                reasons.join("\n")
            ),
            Locale::En => format!(
                "Could not confirm publication.\n\n{}\n\nUse \"Publish again\" to try once more.",
                reasons.join("\n")
            ),
        };
        self.post_note(conversation_id, Message::agent_note(&publisher.id, &run.id, StepKind::Delivery, note, None));
        run.fail();
    }

    /// Fim da execução: cada cópia sai se não tiver alterações sem commit (senão fica para o usuário ver); a branch fica.
    async fn close_work_copies(&self, run: &mut Run) {
        let Some(repositories) = &self.repositories else { return };
        for repository in &mut run.repositories {
            if let Err(error) = repositories.close_copy(repository).await {
                eprintln!("[orquestra-core] cópia isolada do projeto {} não foi fechada: {error}", repository.project);
            }
        }
    }

    /// Onde o agente trabalha: nas cópias abertas (a primeira é a pasta da CLI). O Planejador, ainda sem cópia, recebe as
    /// pastas raiz para ler os repositórios e a lista dos projetos com pasta local.
    async fn workspace_for(&self, run: &Run, step: StepKind) -> (AgentWorkspace, Vec<LocalRepository>) {
        let Some(repositories) = &self.repositories else { return (AgentWorkspace::default(), Vec::new()) };
        if step == StepKind::Plan {
            let projects = repositories.overview().await.repositories.into_iter().filter(|r| r.project.is_some()).collect();
            let roots = repositories.repository_roots().into_iter().map(std::path::PathBuf::from).filter(|root| root.is_dir()).collect();
            return (AgentWorkspace { extra_folders: roots, ..AgentWorkspace::default() }, projects);
        }
        let mut folders = run.open_copies().filter_map(|repository| repository.work_copy.as_deref()).map(std::path::PathBuf::from);
        let workspace = AgentWorkspace { folder: folders.next(), extra_folders: folders.collect(), ..AgentWorkspace::default() };
        (workspace, Vec::new())
    }

    /// Grava um passo da execução em andamento. Sem conseguir gravar, ela falha: as mensagens dos próximos agentes
    /// também não seriam gravadas.
    fn save_step(&self, conversation_id: &str, run: &mut Run) {
        if let Err(error) = self.save_run(conversation_id, run) {
            eprintln!("[orquestra-core] passo da execução não gravado: {error}");
            run.fail();
        }
    }

    /// Vez de um agente com um LLM só.
    async fn agent_turn(&self, conversation: &Conversation, run: &Run, agent: &AgentProfile, step: StepKind, cancel: &CancelSignal) -> Turn {
        let Some(model) = agent.models.first() else { return Turn::Failed };
        let model = self.catalog.canonical_ref(model);
        let Some(prepared) = self.prepare_reply(conversation, run, agent, &model, step, 1).await else { return Turn::Failed };
        self.execute_reply(prepared, cancel).await
    }

    /// Painel do Revisor: avaliação de cada juiz em paralelo, uma rodada de debate (com dois ou mais) e a maioria decide.
    async fn judge_panel(&self, conversation: &Conversation, run: &Run, agent: &AgentProfile, cancel: &CancelSignal) -> Turn {
        let judges: Vec<ModelRef> = agent.models.iter().map(|m| self.catalog.canonical_ref(m)).collect();
        let mut votes = match self.judge_round(conversation, run, agent, &judges, StepKind::JudgeReview, cancel).await {
            Ok(votes) => votes,
            Err(turn) => return turn,
        };
        if judges.len() > 1 {
            if cancel.is_cancelled() {
                return Turn::Cancelled;
            }
            // O debate vê as avaliações que acabaram de ser gravadas.
            let Ok(Some(with_reviews)) = self.repository.get(&conversation.id) else { return Turn::Failed };
            votes = match self.judge_round(&with_reviews, run, agent, &judges, StepKind::JudgeDebate, cancel).await {
                Ok(votes) => votes,
                Err(turn) => return turn,
            };
        }
        let (verdicts, results): (Vec<Verdict>, Vec<ResultSignal>) = votes.into_iter().unzip();
        let verdict = Verdict::of_panel(&verdicts);
        let note = self.panel_note(&judges, &verdicts, verdict);
        let note = Message::agent_note(&agent.id, &run.id, StepKind::Verdict, note, Some(verdict));
        let message_id = note.id.clone();
        self.post_note(&conversation.id, note);
        // O painel tem dúvidas se algum juiz tiver (na última rodada).
        Turn::Done { verdict: Some(verdict), blocker: None, plan: None, result: ResultSignal::of_all(results), message_id }
    }

    /// Uma rodada do painel: todos os juízes respondem ao mesmo tempo. Devolve o voto de cada um, na ordem dos juízes.
    async fn judge_round(
        &self,
        conversation: &Conversation,
        run: &Run,
        agent: &AgentProfile,
        judges: &[ModelRef],
        step: StepKind,
        cancel: &CancelSignal,
    ) -> Result<Vec<(Verdict, ResultSignal)>, Turn> {
        let mut prepared: Vec<PreparedReply> = Vec::new();
        for judge in judges {
            match self.prepare_reply(conversation, run, agent, judge, step, judges.len()).await {
                Some(reply) => prepared.push(reply),
                None => {
                    // Os juízes que já tinham mensagem não ficam "em andamento" para sempre.
                    for reply in prepared {
                        self.record_reply(&reply.tools.conversation_id, &reply.tools.message_id, String::new(), Err(judge_round_stopped().into()), |_| None);
                    }
                    return Err(Turn::Failed);
                }
            }
        }

        // A rodada tem o próprio sinal: o cancelamento do usuário chega a todos os juízes, e a falha de um para os outros
        // (a execução já vai falhar; não vale esperar nem pagar pelas outras avaliações).
        let round_cancel = CancelSignal::default();
        let link = {
            let (user_cancel, round_cancel) = (cancel.clone(), round_cancel.clone());
            tokio::spawn(async move {
                user_cancel.cancelled().await;
                round_cancel.cancel();
            })
        };
        let handles: Vec<_> = prepared
            .into_iter()
            .map(|reply| {
                let (service, round_cancel) = (self.clone(), round_cancel.clone());
                let (conversation_id, message_id) = (reply.tools.conversation_id.clone(), reply.tools.message_id.clone());
                let handle = tokio::spawn(async move {
                    let turn = service.execute_reply(reply, &round_cancel).await;
                    if matches!(turn, Turn::Failed) {
                        round_cancel.cancel();
                    }
                    turn
                });
                (conversation_id, message_id, handle)
            })
            .collect();
        let mut turns = Vec::new();
        for (conversation_id, message_id, handle) in handles {
            let turn = match handle.await {
                Ok(turn) => turn,
                // A tarefa do juiz parou no meio (pânico): a mensagem dele termina com erro.
                Err(_) => {
                    round_cancel.cancel();
                    self.record_reply(&conversation_id, &message_id, String::new(), Err(judge_round_stopped().into()), |_| None);
                    Turn::Failed
                }
            };
            turns.push(turn);
        }
        link.abort();

        // Falha de um juiz pesa mais que os cancelamentos que ela provocou; cancelado pelo usuário, a rodada é cancelada.
        if turns.iter().any(|turn| matches!(turn, Turn::Failed)) && !cancel.is_cancelled() {
            return Err(Turn::Failed);
        }
        turns
            .into_iter()
            .map(|turn| match turn {
                Turn::Done { verdict, result, .. } => Ok((Verdict::or_rejected(verdict), result)),
                Turn::Cancelled | Turn::Failed => Err(Turn::Cancelled),
            })
            .collect()
    }

    /// Cria a mensagem do agente (em streaming) e monta o pedido: o papel com a instrução da etapa e a conversa vista
    /// por ele. Se o provedor não estiver utilizável, a mensagem já termina com o erro (`None`).
    async fn prepare_reply(
        &self,
        conversation: &Conversation,
        run: &Run,
        agent: &AgentProfile,
        model: &ModelRef,
        step: StepKind,
        judge_count: usize,
    ) -> Option<PreparedReply> {
        let message = Message::agent_placeholder(&agent.id, &run.id, step, model);
        let message_id = message.id.clone();
        self.post_note(&conversation.id, message);

        let (provider, model_info) = match self.resolve_usable_model(&model.provider_id, &model.model) {
            Ok(found) => found,
            Err(error) => {
                self.record_reply(&conversation.id, &message_id, String::new(), Err(error.to_string()), |_| None);
                return None;
            }
        };
        let contents = match self.attachments.contents(&prompt_history::attachment_ids(&conversation.messages)) {
            Ok(contents) => contents,
            Err(error) => {
                self.record_reply(&conversation.id, &message_id, String::new(), Err(error), |_| None);
                return None;
            }
        };
        let mut sequence: Vec<String> =
            run.agent_ids.iter().map(|id| self.agents.find(id).map_or_else(removed_agent_name, |a| a.name)).collect();
        // Quem o usuário escolheu para resolver o bloqueio, de fora do pedido, entra no fim da sequência que ele lê.
        let position = match run.agent_ids.iter().position(|id| *id == agent.id) {
            Some(position) => position,
            None => {
                sequence.push(agent.name.clone());
                sequence.len() - 1
            }
        };
        let queue = conversation.queue_id.as_deref().and_then(|id| self.agents.find_queue(id));
        let queue_name = queue.as_ref().map_or_else(|| tr("Fila", "Queue").to_string(), |q| q.name.clone());
        let flow = &run.flow;
        let (mut workspace, local_projects) = self.workspace_for(run, step).await;
        // O teste visual no Chrome vale para o modelo desta resposta (o Testador com Claude), não para os demais.
        workspace.uses_browser = agent.role.capabilities(std::slice::from_ref(model)).contains(&AgentCapability::VisualBrowserTesting);
        let integrations = self.tools.connected_integrations();
        let no_project = step == StepKind::Delivery && run.kind == RunKind::Task && run.repositories.is_empty();
        let publisher_chat = no_project && (run.return_point.is_some()
            || (run.agent_ids.as_slice() == [agent.id.as_str()] && !run.reaches_publisher()));
        let brief = if run.read_only {
            tr(
                "Esta é uma consulta. Responda diretamente à última pergunta usando o histórico e os anexos. Diferencie o que foi proposto, simulado e realmente executado. Indique o que não puder confirmar. Não inicie outra tarefa, não altere arquivos nem publique. Não gere plano de execução, veredito, marcadores de etapa ou pedidos de aprovação.",
                "This is a read-only question. Answer the latest question directly using the conversation and attachments. Distinguish proposals, simulations and work actually performed. State what you cannot verify. Do not start a task, modify files, publish, generate an execution plan, issue a verdict, emit stage markers or request approval."
            ).to_string()
        } else if publisher_chat {
            format!("{} {:?}", tr(
                "Responda ao usuário no chat. Não há repositório vinculado. Só crie um repositório privado quando o usuário pedir explicitamente. Use github_create_repository ou gitlab_create_repository conforme a integração conectada. Se faltar nome ou o host for ambíguo, pergunte no chat. Para conta pessoal omita namespace. Aguarde a aprovação da ferramenta. Não use terminal, não envie arquivos nem abra MR ou PR. Informe o link apenas se a ferramenta confirmar. Integrações:",
                "Reply in chat. No repository is linked. Create a private repository only on explicit user request. Use github_create_repository or gitlab_create_repository for the connected host. Ask in chat for a missing name or ambiguous host. Omit namespace for a personal account. Wait for tool approval. Do not use the terminal, upload files or open a PR. Only report a link confirmed by the tool. Integrations:"
            ), integrations)
        } else if no_project {
            format!("{} {}", tr("Encerre sem ferramentas, perguntas ou sugestões. Responda apenas:", "Finish without tools, questions or suggestions. Reply only:"), no_repository_notice())
        } else { stage_brief(&StageContext {
            queue_name: &queue_name,
            sequence: &sequence,
            position,
            step,
            developer_returns: run.developer_returns,
            judge_count,
            repositories: &run.repositories,
            local_projects: &local_projects,
            is_after_publication: run.is_published && !(step == StepKind::Implementation && run.return_point.is_some()),
            uses_browser: workspace.uses_browser,
            plan_approval: flow.plan_approval,
            result_approval: result_approval_of(run, agent, step),
            resolver_chosen_by_user: run.chosen_resolver_id.as_deref() == Some(agent.id.as_str()) && !run.orchestrator_chose_resolver,
            integrations: &integrations,
            limits: RequestLimits { is_scoped: run.scope.is_some(), is_read_only: run.read_only },
        }) };
        let brief = if !run.read_only && run.previous_publication.as_ref().is_some_and(|p| p.revising) {
            let revision = tr(
                "Este é um novo ciclo de trabalho na mesma branch da publicação anterior. A restrição de leitura da entrega anterior terminou. Mantenha os projetos e branches indicados. O Desenvolvedor pode editar a cópia isolada durante a implementação, respeitando as permissões atuais. Só o Publicador faz commit e push.",
                "This is a new work cycle on the same branch as the previous delivery. The prior delivery's read-only restriction has ended. Keep the specified projects and branches. The Developer may edit the isolated worktree during implementation within current permissions. Only the Publisher commits and pushes."
            );
            format!("{brief}\n\n{revision}")
        } else {
            brief
        };
        let speaker = Speaker { agent_id: &agent.id, provider_id: &model.provider_id, model: &model.model };
        let request = ChatRequest {
            model: model.model.clone(),
            system_prompt: Some(build_system_prompt(&format!("{}\n\n{brief}", agent.instructions()), &self.agents_md.for_provider(&model.provider_id))),
            messages: orchestration_history(&conversation.messages, &speaker, &|m| self.author_label(m), &contents, provider.as_ref()),
            tools: None,
            effort: self.catalog.effort_scale().closest_supported(&model.effort, &model_info.effort_levels),
            workspace,
        };
        let tools = ToolSessionContext {
            conversation_id: conversation.id.clone(),
            message_id,
            // Só consulta: as ferramentas seguem o modo Só planejar, que recusa tudo o que altera algo.
            permission_mode: if run.read_only || (no_project && !publisher_chat) { PermissionMode::Plan } else { conversation.permission_mode },
            publishing_approval: flow.publication.publishing_approval(),
            offers_app_tools: false,
            publisher_chat,
            // Um pedido com escopo (ou só de consulta) não publica: nem commit, nem push, nem MR (a publicação é uma execução
            // sem escopo).
            allows_sending_out: !no_project && run.scope.is_none() && !run.read_only,
        };
        Some(PreparedReply { provider, request, tools, step })
    }

    /// Faz o streaming da resposta preparada e grava o resultado, com o veredito quando a etapa decide.
    async fn execute_reply(&self, reply: PreparedReply, cancel: &CancelSignal) -> Turn {
        let (conversation_id, message_id) = (reply.tools.conversation_id.clone(), reply.tools.message_id.clone());
        let sink = StreamingSink::new(self.events.clone(), &conversation_id, &message_id);
        let outcome = self.stream_with_tools(&reply.provider, reply.request, reply.tools, &sink, cancel).await;
        self.recheck_provider_on_failure(&reply.provider, &outcome);
        let expects_verdict = reply.step.expects_verdict();
        let text = sink.take_text();
        let blocker = BlockerSignal::of_step(reply.step, &text);
        let plan = (reply.step == StepKind::Plan).then(|| PlanSignal::parse(&text));
        let result = ResultSignal::parse(&text);
        let (status, verdict) = self.record_reply(&conversation_id, &message_id, text, outcome, |text| {
            expects_verdict.then(|| Verdict::or_rejected(Verdict::parse(text)))
        });
        match status {
            MessageStatus::Complete => Turn::Done { verdict, blocker, plan, result, message_id },
            MessageStatus::Cancelled => Turn::Cancelled,
            MessageStatus::Error | MessageStatus::Streaming => Turn::Failed,
        }
    }

    /// Acrescenta a mensagem à conversa e avisa a interface.
    fn post_note(&self, conversation_id: &str, message: Message) {
        let posted = message.clone();
        let updated = self.repository.update(conversation_id, &mut |conversation| conversation.push_message(message.clone()));
        match updated {
            Ok(Some(conversation)) => {
                self.events.publish(CoreEvent::MessageCreated(MessageCreated { conversation_id: conversation_id.into(), message: posted }));
                self.events.publish(CoreEvent::ConversationUpdated(conversation.summary()));
            }
            Ok(None) => {}
            Err(error) => eprintln!("[orquestra-core] mensagem do agente não gravada no histórico: {error}"),
        }
    }

    /// Como a resposta de outro agente aparece para quem está respondendo, ex.: "Revisor · juiz GPT-6 Luna · debate".
    fn author_label(&self, message: &Message) -> String {
        let Some(agent_id) = &message.agent_id else { return tr("Resposta anterior", "Previous reply").into() };
        let name = self.agents.find(agent_id).map_or_else(removed_agent_name, |a| a.name);
        match message.step {
            Some(step @ (StepKind::JudgeReview | StepKind::JudgeDebate)) => {
                let judge = self.model_name(message.provider_id.as_deref().unwrap_or_default(), message.model.as_deref().unwrap_or_default());
                format!("{name} · {} {judge} · {}", tr("juiz", "judge"), step.label())
            }
            Some(step) => format!("{name} · {}", step.label()),
            None => name,
        }
    }

    fn model_name(&self, provider_id: &str, model: &str) -> String {
        self.catalog
            .find_provider(provider_id)
            .and_then(|provider| provider.info().models.into_iter().find(|m| m.id == model).map(|m| m.name))
            .unwrap_or_else(|| model.to_string())
    }

    /// Resultado do painel em texto: a decisão, a contagem e o voto de cada juiz.
    fn panel_note(&self, judges: &[ModelRef], votes: &[Verdict], verdict: Verdict) -> String {
        let approvals = votes.iter().filter(|v| **v == Verdict::Approved).count();
        let is_approved = verdict == Verdict::Approved;
        // Os juízes não se repetem: o agente não aceita o mesmo modelo duas vezes.
        let rows: Vec<String> = judges
            .iter()
            .zip(votes)
            .map(|(judge, vote)| {
                let vote = if *vote == Verdict::Approved { tr("aprovou", "approved") } else { tr("reprovou", "rejected") };
                format!("| {} | {vote} |", self.model_name(&judge.provider_id, &judge.model))
            })
            .collect();
        let (total, rows) = (votes.len(), rows.join("\n"));
        match locale() {
            Locale::PtBr => {
                let decision = if is_approved { "aprovada" } else { "reprovada" };
                format!("**Implementação {decision} pelo painel** ({approvals} de {total} juízes aprovaram).\n\n| Juiz | Voto final |\n|---|---|\n{rows}")
            }
            Locale::En => {
                let decision = if is_approved { "approved" } else { "rejected" };
                format!("**Implementation {decision} by the panel** ({approvals} of {total} judges approved).\n\n| Judge | Final vote |\n|---|---|\n{rows}")
            }
        }
    }

    fn publish_run(&self, conversation_id: &str, run: &Run) {
        self.events.publish(CoreEvent::RunUpdated(RunUpdated { conversation_id: conversation_id.into(), run: run.clone() }));
    }

    /// Grava a execução e avisa a interface (nada a avisar se a conversa foi excluída).
    fn save_run(&self, conversation_id: &str, run: &Run) -> Result<(), AppError> {
        if self.persist_run(conversation_id, run)? {
            self.publish_run(conversation_id, run);
        }
        Ok(())
    }

    /// Grava a execução sem avisar. Devolve se gravou (falso: a conversa foi excluída).
    fn persist_run(&self, conversation_id: &str, run: &Run) -> Result<bool, AppError> {
        let updated = self.repository.update(conversation_id, &mut |conversation| conversation.run = Some(run.clone())).map_err(AppError::Internal)?;
        Ok(updated.is_some())
    }
}

/// Fim da mensagem de um juiz quando a rodada do painel para antes de ele responder.
fn judge_round_stopped() -> &'static str {
    tr(
        "A avaliação deste juiz parou: o painel não conseguiu continuar a rodada.",
        "This judge's review stopped: the panel could not continue the round.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::seed::default_agents;
    use crate::domain::locale::with_locale;

    #[test]
    fn the_missing_models_message_follows_the_language_and_matches_the_screen() {
        let agents = default_agents();
        let named = |name: &str, uses_global_model| AgentProfile { name: name.into(), uses_global_model, ..agents[0].clone() };
        let (global, tester, reviewer) = (named("Planejador", true), named("Testador", false), named("Revisor", false));
        assert_eq!(missing_queue_models_message(&[&global]), "Defina o LLM global dos agentes para usar esta fila.");
        assert_eq!(missing_queue_models_message(&[&tester, &reviewer]), "Defina o LLM dos agentes Testador e Revisor para usar esta fila.");
        with_locale(Locale::En, || {
            assert_eq!(missing_queue_models_message(&[&global]), "Set the agents' global LLM to use this queue.");
            assert_eq!(missing_queue_models_message(&[&tester]), "Set the LLM of agent Testador to use this queue.");
            assert_eq!(
                missing_queue_models_message(&[&global, &tester, &reviewer]),
                "Set the agents' global LLM and the LLM of agents Testador and Revisor to use this queue."
            );
            assert_eq!(not_resumable().split(':').next(), Some("That agent can't continue this run"));
        });
    }
}
