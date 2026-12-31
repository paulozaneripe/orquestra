mod orchestration;
mod routing;
pub(crate) use orchestration::no_repository_notice;

pub use routing::{ResumeOption, RouteCommand, RouterModelChoice};

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::application::agent_service::AgentService;
use crate::application::agents_md_service::AgentsMdService;
use crate::application::catalog_service::CatalogService;
use crate::application::conversation_title::generate_title;
use crate::application::error::AppError;
use crate::application::events::{ChatDelta, ChatDone, ChatErrorEvent, ChatProgress, CoreEvent, FinishReason};
use crate::application::merge_request_service::MergeRequestService;
use crate::application::prompt_history::{self, prompt_history};
use crate::application::repository_service::RepositoryService;
use crate::application::system_prompt::build_system_prompt;
use crate::application::tool_hub::{ToolHub, ToolSessionContext};
use crate::application::ports::{
    AgentWorkspace, AttachmentStore, CancelSignal, ChatActivity, ChatOutcome, ChatRequest, ConversationRepository, EventPublisher, LlmProvider,
    StopReason, TokenSink,
};
use crate::domain::attachment::check_message_attachments;
use crate::domain::agent::{AgentProfile, ModelRef};
use crate::domain::effort::{Effort, PermissionMode};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::{AfterRecipient, RequestScope, Verdict};
use crate::domain::recovery::OrchestratorLlm;
use crate::domain::routing::RouteNote;
use crate::domain::queue::{OrchestrationQueue, DEFAULT_QUEUE_ID};
use crate::domain::provider::ModelInfo;
use crate::domain::tools::PublishingApproval;
use crate::domain::conversation::{
    Conversation, ConversationCursor, ConversationPage, ConversationSearchHit, ConversationSummary, ConversationView, Message,
    MessagePage, MessageStatus,
};

/// Conversas por página na barra lateral quando a interface não informa.
pub const DEFAULT_PAGE_SIZE: usize = 50;
const MAX_PAGE_SIZE: usize = 200;
/// Mensagens entregues ao abrir a conversa e a cada página de mensagens anteriores.
pub const MESSAGE_PAGE_SIZE: usize = 40;
const MAX_MESSAGE_PAGE_SIZE: usize = 200;
/// Resultados da busca: o bastante para escolher, sem varrer o histórico inteiro.
const SEARCH_LIMIT: usize = 30;

/// Recusa quando a conversa não existe (excluída, ou id desconhecido).
fn conversation_not_found(conversation_id: &str) -> AppError {
    AppError::NotFound(format!("{} '{conversation_id}'", tr("conversa", "conversation")))
}

pub struct SendMessageCommand {
    pub conversation_id: Option<String>,
    /// Fila do chat novo; `None` = chat livre. Ignorado ao continuar uma conversa (ela já tem a sua).
    pub queue_id: Option<String>,
    /// Modelo da barra do compositor: vale no chat livre. No chat de fila responde o LLM do agente, com o esforço dele.
    pub provider_id: String,
    pub model: String,
    pub content: String,
    /// Anexos pendentes (de `attachments.add`) que vão com a mensagem, na ordem do compositor.
    pub attachment_ids: Vec<String>,
    /// Esforço pedido no chat livre; o núcleo ajusta ao nível mais próximo que o modelo aceita.
    pub effort: Effort,
    /// Modo de permissão da conversa (vale para todos os agentes dela).
    pub permission_mode: PermissionMode,
    /// Chat de fila com a execução parada (concluída, reprovada, com falha...): o agente a quem a mensagem vai (a execução
    /// retoma nele). Sem ele, a mensagem é um pedido novo, pela fila inteira.
    pub resume_agent_id: Option<String>,
    /// Depois do agente escolhido: a fila segue dele em diante, ou volta a onde a execução estava.
    pub after_recipient: AfterRecipient,
    /// Chat de fila, pedido novo dirigido a um agente: a execução leva só a fatia dele (`RequestScope`). Sem ele, a fila
    /// inteira. Não vale com uma decisão esperando o usuário nem com a mensagem a um agente da execução parada.
    pub scope: Option<RequestScope>,
    pub direct_mention: bool,
    /// Chat de fila, pedido novo só de consulta (`Run::read_only`); mesmas condições do escopo.
    pub read_only: bool,
    /// A escolha automática que levou a mensagem (só registro: o destino vem dos campos acima).
    pub routing: Option<RouteNote>,
    /// Chat de fila, pedido novo: o LLM do Orquestrador das Configurações, que decide quando algo dá errado. Sem ele, o
    /// padrão.
    pub orchestrator: Option<OrchestratorLlm>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendReceipt {
    pub conversation_id: String,
    pub user_message_id: String,
    /// Resposta que começa já (chat livre). No chat de fila é nulo: as respostas dos agentes chegam por `message.created`.
    pub assistant_message_id: Option<String>,
}

/// Caso de uso de conversa: registra mensagens, dispara o streaming e permite cancelar.
#[derive(Clone)]
pub struct ChatService {
    catalog: Arc<CatalogService>,
    agents: Arc<AgentService>,
    agents_md: Arc<AgentsMdService>,
    repository: Arc<dyn ConversationRepository>,
    attachments: Arc<dyn AttachmentStore>,
    events: Arc<dyn EventPublisher>,
    tools: Arc<ToolHub>,
    /// Perfil git do Orquestra para os comandos dos agentes; sem ele, o git deles usa a configuração do usuário.
    repositories: Option<Arc<RepositoryService>>,
    /// Confere no GitLab, no fim da entrega, se cada branch ficou com MR; sem ele, a entrega vale pelo que o agente fez.
    merge_requests: Option<Arc<MergeRequestService>>,
    running: Arc<Mutex<HashMap<String, CancelSignal>>>,
    /// Escolhas automáticas em andamento, pelo id do pedido: a tela pode cancelar.
    routing: Arc<Mutex<HashMap<String, CancelSignal>>>,
}

impl ChatService {
    pub fn new(
        catalog: Arc<CatalogService>,
        agents: Arc<AgentService>,
        agents_md: Arc<AgentsMdService>,
        repository: Arc<dyn ConversationRepository>,
        attachments: Arc<dyn AttachmentStore>,
        events: Arc<dyn EventPublisher>,
        tools: Arc<ToolHub>,
    ) -> Self {
        Self { catalog, agents, agents_md, repository, attachments, events, tools, repositories: None, merge_requests: None, running: Arc::default(), routing: Arc::default() }
    }

    /// Os comandos git dos agentes passam a usar o perfil do Orquestra.
    pub fn with_repositories(mut self, repositories: Arc<RepositoryService>) -> Self {
        self.repositories = Some(repositories);
        self
    }

    /// A entrega só termina como entregue com um MR aberto (ou aceito) em cada branch.
    pub fn with_merge_requests(mut self, merge_requests: Arc<MergeRequestService>) -> Self {
        self.merge_requests = Some(merge_requests);
        self
    }

    /// Registra a mensagem do usuário e inicia a resposta em segundo plano.
    /// Deve ser chamado dentro de um runtime tokio.
    pub fn send(&self, command: SendMessageCommand) -> Result<SendReceipt, AppError> {
        let content = command.content.trim().to_string();
        let mut seen = HashSet::new();
        let attachment_ids: Vec<String> = command.attachment_ids.iter().filter(|id| seen.insert(id.as_str())).cloned().collect();
        if content.is_empty() && attachment_ids.is_empty() {
            return Err(AppError::InvalidParams(tr("a mensagem está vazia", "the message is empty").into()));
        }

        // Reserva antes de ler: com a conversa reservada, nada mais grava nela até a nova resposta ou execução começar.
        let (mut conversation, reservation) = match &command.conversation_id {
            Some(id) => {
                let reservation = self.reserve_stream(id)?;
                let conversation = self.repository.get(id).map_err(AppError::Internal)?.ok_or_else(|| conversation_not_found(id))?;
                (conversation, reservation)
            }
            None => {
                let agent = self.responding_agent(command.queue_id.as_deref())?;
                let conversation = Conversation::new(&agent.id, command.queue_id.as_deref(), &command.provider_id, &command.model);
                let reservation = self.reserve_stream(&conversation.id)?;
                (conversation, reservation)
            }
        };
        if conversation.queue_id.is_some() {
            return self.send_to_queue(conversation, reservation, command, content, attachment_ids);
        }
        // Agente personalizado excluído depois da conversa: segue com o agente do chat livre.
        let agent = self.agents.find(&conversation.agent_id).unwrap_or_else(|| self.agents.general_agent());
        // Chat livre: o modelo e o esforço da barra do compositor.
        let reply_model = ModelRef { provider_id: command.provider_id.clone(), model: command.model.clone(), effort: command.effort };

        let (provider, model_info) = self.resolve_usable_model(&reply_model.provider_id, &reply_model.model)?;
        let attachments = self.attachments.pending(&attachment_ids).map_err(AppError::InvalidParams)?;
        check_message_attachments(&attachments).map_err(AppError::RuleViolated)?;
        if let Some(refused) = attachments.iter().find(|a| !provider.accepts_attachment(a.kind)) {
            let (provider_name, kind, name) = (provider.info().name, refused.kind.label(), &refused.name);
            return Err(AppError::RuleViolated(match locale() {
                Locale::PtBr => format!("{provider_name} não lê {kind} ({name}). Escolha um modelo de outro provedor ou remova o anexo."),
                Locale::En => format!("{provider_name} can't read this {kind} ({name}). Choose a model from another provider or remove the attachment."),
            }));
        }
        let user_message = Message::user(content).with_attachments(attachments);
        let assistant_message = Message::assistant_placeholder(&reply_model.provider_id, &reply_model.model);
        let receipt = SendReceipt {
            conversation_id: conversation.id.clone(),
            user_message_id: user_message.id.clone(),
            assistant_message_id: Some(assistant_message.id.clone()),
        };
        let assistant_message_id = assistant_message.id.clone();

        conversation.provider_id = reply_model.provider_id.clone();
        conversation.model = reply_model.model.clone();
        conversation.effort = reply_model.effort.clone();
        conversation.permission_mode = command.permission_mode;
        conversation.push_message(user_message);
        let contents = self.attachments.contents(&prompt_history::attachment_ids(&conversation.messages)).map_err(AppError::Internal)?;
        let request = ChatRequest {
            model: reply_model.model.clone(),
            system_prompt: Some(build_system_prompt(&agent.instructions(), &self.agents_md.for_provider(&reply_model.provider_id))),
            messages: prompt_history(&conversation.messages, &contents, provider.as_ref()),
            tools: None,
            effort: self.catalog.effort_scale().closest_supported(&reply_model.effort, &model_info.effort_levels),
            workspace: AgentWorkspace::default(),
        };
        let tools = ToolSessionContext {
            conversation_id: conversation.id.clone(),
            message_id: assistant_message_id.clone(),
            permission_mode: conversation.permission_mode,
            // Chat livre: escrever no GitLab ou no YouTrack segue o modo de permissão, como os outros comandos.
            publishing_approval: PublishingApproval::ByPermissionMode,
            // Só o chat livre cria agentes, filas e servidores MCP: nas filas, os agentes estão trabalhando numa tarefa.
            offers_app_tools: true,
            publisher_chat: false,
            allows_sending_out: true,
        };
        conversation.push_message(assistant_message);

        self.repository.save(&conversation).map_err(AppError::Internal)?;
        self.events.publish(CoreEvent::ConversationUpdated(conversation.summary()));

        self.spawn_stream(provider, request, tools, reservation);

        Ok(receipt)
    }

    /// Agente dono da conversa nova. Chat livre: o agente geral. Chat de fila: o primeiro da fila (a execução passa por todos).
    fn responding_agent(&self, queue_id: Option<&str>) -> Result<AgentProfile, AppError> {
        let Some(queue_id) = queue_id else { return Ok(self.agents.general_agent()) };
        let queue = self.agents.find_queue(queue_id).ok_or_else(|| AppError::NotFound(format!("{} '{queue_id}'", tr("fila", "queue"))))?;
        queue.agent_ids.first().and_then(|id| self.agents.find(id)).ok_or_else(|| {
            AppError::Internal(match locale() {
                Locale::PtBr => format!("a fila '{queue_id}' não tem agentes válidos"),
                Locale::En => format!("queue '{queue_id}' has no valid agents"),
            })
        })
    }

    /// Sinaliza o cancelamento da resposta em andamento. Retorna false se não havia nenhuma.
    pub fn cancel(&self, conversation_id: &str) -> bool {
        match self.running.lock().unwrap().get(conversation_id) {
            Some(signal) => {
                signal.cancel();
                true
            }
            None => false,
        }
    }

    /// Página de resumos, das mais recentes para as mais antigas, depois do cursor.
    pub fn list_conversations(&self, limit: Option<usize>, after: Option<&ConversationCursor>) -> Result<ConversationPage, AppError> {
        let limit = limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
        self.repository.list(limit, after).map_err(AppError::Internal)
    }

    /// Abre a conversa com as mensagens mais recentes; as anteriores vêm por `older_messages`.
    pub fn get_conversation(&self, conversation_id: &str) -> Result<ConversationView, AppError> {
        self.repository
            .get_recent(conversation_id, MESSAGE_PAGE_SIZE)
            .map_err(AppError::Internal)?
            .ok_or_else(|| conversation_not_found(conversation_id))
    }

    /// Mensagens anteriores à mais antiga que a interface já tem, em ordem cronológica.
    pub fn older_messages(&self, conversation_id: &str, before_message_id: &str, limit: Option<usize>) -> Result<MessagePage, AppError> {
        let limit = limit.unwrap_or(MESSAGE_PAGE_SIZE).clamp(1, MAX_MESSAGE_PAGE_SIZE);
        self.repository.messages_before(conversation_id, before_message_id, limit).map_err(AppError::InvalidParams)
    }

    /// Busca no título e nas mensagens de todas as conversas, inclusive as que a barra lateral ainda não carregou.
    pub fn search_conversations(&self, query: &str) -> Result<Vec<ConversationSearchHit>, AppError> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        self.repository.search(query, SEARCH_LIMIT).map_err(AppError::Internal)
    }

    /// Título escolhido pelo usuário; a geração automática não o troca mais.
    pub fn rename_conversation(&self, conversation_id: &str, title: &str) -> Result<ConversationSummary, AppError> {
        let mut rule: Result<(), String> = Ok(());
        let updated = self
            .repository
            .update(conversation_id, &mut |conversation| rule = conversation.rename(title))
            .map_err(AppError::Internal)?
            .ok_or_else(|| conversation_not_found(conversation_id))?;
        // A regra é checada dentro do update; se recusou, nada mudou na conversa gravada.
        rule.map_err(AppError::RuleViolated)?;
        let summary = updated.summary();
        self.events.publish(CoreEvent::ConversationUpdated(summary.clone()));
        Ok(summary)
    }

    /// Ao abrir o app: respostas que estavam em andamento quando ele fechou viram canceladas.
    pub fn close_interrupted_replies(&self) -> Result<usize, AppError> {
        self.repository.close_interrupted_replies().map_err(AppError::Internal)
    }

    /// Exclui a fila personalizada; as conversas dela continuam, na fila Padrão.
    pub fn delete_queue(&self, queue_id: &str) -> Result<Vec<OrchestrationQueue>, AppError> {
        let queues = self.agents.delete_queue(queue_id)?;
        self.adopt_conversations_of_missing_queues()?;
        Ok(queues)
    }

    /// Conversas cuja fila não existe mais (excluída agora ou antes desta regra) passam para a fila Padrão: continuam
    /// recebendo pedidos. A execução em andamento não muda (ela guarda os próprios agentes). Devolve quantas mudaram.
    pub fn adopt_conversations_of_missing_queues(&self) -> Result<usize, AppError> {
        let existing: Vec<String> = self.agents.list_queues().into_iter().map(|queue| queue.id).collect();
        self.repository.move_off_missing_queues(&existing, DEFAULT_QUEUE_ID).map_err(AppError::Internal)
    }

    /// Remove a conversa, cancelando antes qualquer resposta em andamento.
    pub fn delete_conversation(&self, conversation_id: &str) -> Result<(), AppError> {
        self.cancel(conversation_id);
        if !self.repository.delete(conversation_id).map_err(AppError::Internal)? {
            return Err(conversation_not_found(conversation_id));
        }
        Ok(())
    }

    /// Reserva atomicamente o direito de responder na conversa (uma resposta por vez). A reserva é liberada quando sai
    /// de escopo, inclusive num erro ou pânico no meio do caminho.
    fn reserve_stream(&self, conversation_id: &str) -> Result<StreamReservation, AppError> {
        let mut running = self.running.lock().unwrap();
        if running.contains_key(conversation_id) {
            return Err(AppError::InvalidParams(
                tr("já existe uma resposta em andamento nesta conversa", "a reply is already in progress in this conversation").into(),
            ));
        }
        let cancel = CancelSignal::default();
        running.insert(conversation_id.to_string(), cancel.clone());
        Ok(StreamReservation { running: self.running.clone(), conversation_id: conversation_id.to_string(), cancel })
    }

    fn resolve_usable_model(&self, provider_id: &str, model: &str) -> Result<(Arc<dyn LlmProvider>, ModelInfo), AppError> {
        let provider = self
            .catalog
            .find_provider(provider_id)
            .ok_or_else(|| AppError::NotFound(format!("{} '{provider_id}'", tr("provedor", "provider"))))?;
        let info = provider.info();
        if !info.status.is_usable() {
            let reason = info.status_detail.unwrap_or_else(|| tr("A conta não está pronta.", "The account is not ready.").into());
            let name = &info.name;
            return Err(AppError::ProviderUnavailable(match locale() {
                Locale::PtBr => format!("{name} não está pronto. {reason} Confira em Configurações > Provedores."),
                Locale::En => format!("{name} is not ready. {reason} Check Settings > Providers."),
            }));
        }
        let Some(model_info) = info.models.into_iter().find(|m| m.id == model) else {
            return Err(AppError::InvalidParams(match locale() {
                Locale::PtBr => format!("modelo '{model}' não pertence a {}", info.name),
                Locale::En => format!("model '{model}' does not belong to {}", info.name),
            }));
        };
        Ok((provider, model_info))
    }

    /// Resposta do chat livre: grava o fim, libera a conversa e só então avisa (quem reage ao chat.done já pode enviar).
    fn spawn_stream(&self, provider: Arc<dyn LlmProvider>, request: ChatRequest, tools: ToolSessionContext, reservation: StreamReservation) {
        let service = self.clone();
        tokio::spawn(async move {
            let (conversation_id, message_id) = (tools.conversation_id.clone(), tools.message_id.clone());
            let sink = StreamingSink::new(service.events.clone(), &conversation_id, &message_id);
            let outcome = service.stream_with_tools(&provider, request, tools, &sink, &reservation.cancel).await;
            service.recheck_provider_on_failure(&provider, &outcome);
            let recorded = service.save_reply(&conversation_id, &message_id, sink.take_text(), outcome, |_| None);
            drop(reservation);
            service.publish_reply(&conversation_id, &message_id, recorded);
        });
    }

    /// Faz o streaming com as ferramentas do Orquestra: a sessão (o token que a CLI recebe) vale só enquanto a resposta dura.
    async fn stream_with_tools(
        &self,
        provider: &Arc<dyn LlmProvider>,
        mut request: ChatRequest,
        tools: ToolSessionContext,
        sink: &dyn TokenSink,
        cancel: &CancelSignal,
    ) -> Result<ChatOutcome, String> {
        let session = self.tools.open_session(tools);
        request.tools = session.endpoint();
        request.workspace.env = self.repositories.as_ref().map(|repositories| repositories.agent_git_env()).unwrap_or_default();
        provider.stream_chat(request, sink, cancel).await
    }

    /// Grava o fim de uma resposta e avisa a interface. Devolve o estado final da mensagem e o veredito.
    /// A conta da CLI muda por fora do app (logout, assinatura vencida): depois de uma falha o provedor é conferido de
    /// novo em segundo plano, e a tela e os próximos envios veem a situação real em vez de "pronto".
    fn recheck_provider_on_failure(&self, provider: &Arc<dyn LlmProvider>, outcome: &Result<ChatOutcome, String>) {
        if outcome.is_ok() {
            return;
        }
        let (catalog, provider_id) = (self.catalog.clone(), provider.id().to_string());
        tokio::spawn(async move {
            if let Err(error) = catalog.refresh(&provider_id).await {
                eprintln!("[orquestra-core] '{provider_id}' não conferido depois da falha: {error}");
            }
        });
    }

    fn record_reply(
        &self,
        conversation_id: &str,
        message_id: &str,
        text: String,
        outcome: Result<ChatOutcome, String>,
        verdict_of: impl Fn(&str) -> Option<Verdict>,
    ) -> (MessageStatus, Option<Verdict>) {
        let recorded = self.save_reply(conversation_id, message_id, text, outcome, verdict_of);
        let result = (recorded.status, recorded.verdict);
        self.publish_reply(conversation_id, message_id, recorded);
        result
    }

    /// Grava o fim de uma resposta: texto, estado, contexto ocupado e o veredito que `verdict_of` ler do texto completo.
    fn save_reply(
        &self,
        conversation_id: &str,
        message_id: &str,
        text: String,
        outcome: Result<ChatOutcome, String>,
        verdict_of: impl Fn(&str) -> Option<Verdict>,
    ) -> RecordedReply {
        let context_tokens = outcome.as_ref().ok().map(|o| o.usage.context_tokens()).filter(|tokens| *tokens > 0);
        let outcome = outcome.map(|o| finish_reason(o.stop_reason));
        let status = match &outcome {
            Ok(FinishReason::Cancelled) => MessageStatus::Cancelled,
            Ok(_) => MessageStatus::Complete,
            Err(_) => MessageStatus::Error,
        };
        let verdict = if status == MessageStatus::Complete { verdict_of(&text) } else { None };
        let mut wants_title = false;
        let updated = self.repository.update(conversation_id, &mut |conversation| {
            if let Some(message) = conversation.find_message_mut(message_id) {
                message.content = text.clone();
                message.status = status;
                message.verdict = verdict;
                message.context_tokens = context_tokens;
            }
            if context_tokens.is_some() {
                conversation.context_tokens = context_tokens;
            }
            conversation.touch();
            // Cada resposta completa é uma chance de trocar o título provisório por um resumo.
            wants_title = status == MessageStatus::Complete && conversation.claim_title_attempt();
        });
        let saved = match updated {
            Ok(Some(conversation)) => Saved::Updated(conversation),
            Ok(None) => Saved::ConversationDeleted,
            Err(error) => {
                eprintln!("[orquestra-core] resposta não gravada no histórico: {error}");
                Saved::Failed
            }
        };
        RecordedReply { status, verdict, context_tokens, outcome, saved, wants_title }
    }

    /// Avisa a interface do fim gravado por `save_reply` e tenta trocar o título provisório.
    fn publish_reply(&self, conversation_id: &str, message_id: &str, recorded: RecordedReply) {
        let conversation = match recorded.saved {
            // Conversa excluída durante a resposta: não há o que avisar.
            Saved::ConversationDeleted => return,
            Saved::Updated(conversation) => Some(conversation),
            Saved::Failed => None,
        };
        if let Some(conversation) = &conversation {
            self.events.publish(CoreEvent::ConversationUpdated(conversation.summary()));
        }
        let event = match recorded.outcome {
            Ok(finish_reason) => CoreEvent::ChatDone(ChatDone {
                conversation_id: conversation_id.into(),
                message_id: message_id.into(),
                finish_reason,
                verdict: recorded.verdict,
                context_tokens: recorded.context_tokens,
            }),
            Err(message) => CoreEvent::ChatError(ChatErrorEvent {
                conversation_id: conversation_id.into(),
                message_id: message_id.into(),
                message,
            }),
        };
        self.events.publish(event);
        if let Some(conversation) = conversation.filter(|_| recorded.wants_title) {
            self.spawn_title(conversation);
        }
    }
}

/// Fim de uma resposta já gravado, pronto para ser avisado.
struct RecordedReply {
    status: MessageStatus,
    verdict: Option<Verdict>,
    context_tokens: Option<u64>,
    outcome: Result<FinishReason, String>,
    saved: Saved,
    wants_title: bool,
}

/// Como ficou a gravação de uma resposta.
enum Saved {
    Updated(Conversation),
    ConversationDeleted,
    /// Não gravou (o erro já foi registrado); a interface ainda recebe o fim da resposta.
    Failed,
}

/// Direito de responder numa conversa, com o sinal de cancelamento; ao sair de escopo, libera a conversa.
struct StreamReservation {
    running: Arc<Mutex<HashMap<String, CancelSignal>>>,
    conversation_id: String,
    cancel: CancelSignal,
}

impl Drop for StreamReservation {
    fn drop(&mut self) {
        if let Ok(mut running) = self.running.lock() {
            running.remove(&self.conversation_id);
        }
    }
}

impl ChatService {
    /// Pede o título ao modelo barato do provedor da conversa, sem atrasar nada; em falha, fica o provisório.
    fn spawn_title(&self, conversation: Conversation) {
        let Some(provider) = self.catalog.find_provider(&conversation.provider_id) else { return };
        let Some(model) = provider.utility_model(&conversation.model) else { return };
        let service = self.clone();
        tokio::spawn(async move {
            match generate_title(provider.as_ref(), model, &conversation.messages).await {
                Ok(Some(title)) => service.apply_title(&conversation.id, &title),
                Ok(None) => {}
                Err(error) => eprintln!("[orquestra-core] título da conversa não gerado: {error}"),
            }
        });
    }

    fn apply_title(&self, conversation_id: &str, title: &str) {
        let mut changed = false;
        let updated = self.repository.update(conversation_id, &mut |conversation| {
            changed = conversation.apply_generated_title(title);
        });
        match updated {
            Ok(Some(conversation)) if changed => self.events.publish(CoreEvent::ConversationUpdated(conversation.summary())),
            Ok(_) => {}
            Err(error) => eprintln!("[orquestra-core] título não gravado no histórico: {error}"),
        }
    }
}

/// Como o fim da resposta aparece para a interface. Sem ferramentas na conversa simples, pedir ferramenta encerra o turno.
fn finish_reason(stop_reason: StopReason) -> FinishReason {
    match stop_reason {
        StopReason::EndTurn => FinishReason::Stop,
        StopReason::MaxTokens => FinishReason::Length,
        StopReason::Cancelled => FinishReason::Cancelled,
    }
}

/// Intervalo mínimo entre dois avisos que só mudam a contagem de tokens (a atividade nova sai na hora).
const TOKEN_PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// Publica cada trecho como evento e acumula o texto final.
struct StreamingSink {
    events: Arc<dyn EventPublisher>,
    conversation_id: String,
    message_id: String,
    text: Mutex<String>,
    progress: Mutex<Progress>,
}

/// Andamento já publicado da resposta.
#[derive(Default)]
struct Progress {
    activity: Option<ChatActivity>,
    output_tokens: Option<u64>,
    published_at: Option<Instant>,
}

impl StreamingSink {
    fn new(events: Arc<dyn EventPublisher>, conversation_id: &str, message_id: &str) -> Self {
        Self {
            events,
            conversation_id: conversation_id.into(),
            message_id: message_id.into(),
            text: Mutex::new(String::new()),
            progress: Mutex::default(),
        }
    }

    fn publish_progress(&self, progress: &mut Progress) {
        progress.published_at = Some(Instant::now());
        self.events.publish(CoreEvent::ChatProgress(ChatProgress {
            conversation_id: self.conversation_id.clone(),
            message_id: self.message_id.clone(),
            activity: progress.activity.clone(),
            output_tokens: progress.output_tokens,
        }));
    }

    fn take_text(&self) -> String {
        std::mem::take(&mut *self.text.lock().unwrap())
    }
}

impl TokenSink for StreamingSink {
    fn push(&self, delta: &str) {
        self.text.lock().unwrap().push_str(delta);
        self.events.publish(CoreEvent::ChatDelta(ChatDelta {
            conversation_id: self.conversation_id.clone(),
            message_id: self.message_id.clone(),
            delta: delta.into(),
        }));
    }

    fn activity(&self, activity: ChatActivity) {
        let mut progress = self.progress.lock().unwrap();
        if progress.activity.as_ref() == Some(&activity) {
            return;
        }
        progress.activity = Some(activity);
        self.publish_progress(&mut progress);
    }

    fn output_tokens(&self, tokens: u64) {
        let mut progress = self.progress.lock().unwrap();
        if progress.output_tokens == Some(tokens) {
            return;
        }
        progress.output_tokens = Some(tokens);
        if progress.published_at.is_some_and(|at| at.elapsed() < TOKEN_PROGRESS_INTERVAL) {
            return;
        }
        self.publish_progress(&mut progress);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::providers::all_providers;
    use crate::adapters::outbound::seed::default_agents;
    use crate::adapters::outbound::storage::memory::{InMemoryAgentRepository, InMemoryAgentsMdRepository};
    use crate::adapters::outbound::storage::sqlite_conversations::SqliteConversationRepository;

    struct SilentPublisher;
    impl EventPublisher for SilentPublisher {
        fn publish(&self, _: CoreEvent) {}
    }

    fn service() -> ChatService {
        service_with(all_providers(&std::env::temp_dir().join("orquestra-testes"), true))
    }

    fn service_with(providers: Vec<Arc<dyn LlmProvider>>) -> ChatService {
        let catalog = Arc::new(CatalogService::new(providers));
        let agents = Arc::new(AgentService::new(default_agents, catalog.clone(), Arc::new(InMemoryAgentRepository::default())));
        let agents_md = Arc::new(AgentsMdService::new(catalog.clone(), Arc::new(InMemoryAgentsMdRepository::default())));
        let repository = Arc::new(SqliteConversationRepository::open_in_memory());
        ChatService::new(catalog, agents, agents_md, repository.clone(), repository, Arc::new(SilentPublisher), ToolHub::offline())
    }

    fn command(conversation_id: Option<String>, provider_id: &str, model: &str, content: &str) -> SendMessageCommand {
        SendMessageCommand {
            conversation_id,
            queue_id: None,
            provider_id: provider_id.into(),
            model: model.into(),
            content: content.into(),
            attachment_ids: Vec::new(),
            effort: Effort::default(),
            permission_mode: PermissionMode::default(),
            resume_agent_id: None,
            after_recipient: AfterRecipient::default(),
            scope: None,
            direct_mention: false,
            read_only: false,
            routing: None,
            orchestrator: None,
        }
    }

    #[tokio::test]
    async fn free_chat_uses_the_general_agent_and_queue_chat_its_first_agent() {
        let service = service();
        let free = service.send(command(None, "demo", "demo-echo", "oi")).unwrap();
        let conversation = service.get_conversation(&free.conversation_id).unwrap().conversation;
        assert_eq!((conversation.agent_id.as_str(), conversation.queue_id), ("assistant", None));

        // Sem LLM no agente que responde, a fila não cai no modelo da barra: pede para definir.
        let queued = || {
            let mut queued = command(None, "demo", "demo-echo", "planeje");
            queued.queue_id = Some("default".into());
            queued.effort = Effort::low();
            queued
        };
        let refused = service.send(queued());
        let expected = "Defina o LLM global dos agentes para usar esta fila.";
        assert!(matches!(refused, Err(AppError::RuleViolated(ref m)) if m == expected), "{refused:?}");

        // Basta um agente da fila sem LLM para recusar, mesmo que o que responde tenha.
        let demo = |effort| vec![ModelRef { provider_id: "demo".into(), model: "demo-echo".into(), effort }];
        service.agents.set_models("planner", demo(Effort::from_key("high").unwrap())).unwrap();
        for id in ["developer", "tester"] {
            service.agents.set_models(id, demo(Effort::default())).unwrap();
        }
        let refused = service.send(queued());
        assert!(matches!(refused, Err(AppError::RuleViolated(ref m)) if m == "Defina o LLM global dos agentes para usar esta fila."), "{refused:?}");
        // Um LLM específico que saiu do catálogo é pedido pelo nome do agente.
        service.agents.set_models("reviewer", vec![]).unwrap();
        let refused = service.send(queued());
        assert!(matches!(refused, Err(AppError::RuleViolated(ref m)) if m == "Defina o LLM do agente Revisor para usar esta fila."), "{refused:?}");

        // Com todos definidos, responde o modelo do agente com o esforço dele, não os da barra.
        service.agents.set_models("reviewer", demo(Effort::default())).unwrap();
        let mut from_bar = queued();
        from_bar.provider_id = "anthropic".into();
        from_bar.model = "claude-opus-5-5".into();
        let receipt = service.send(from_bar).unwrap();
        let conversation = service.get_conversation(&receipt.conversation_id).unwrap().conversation;
        assert_eq!((conversation.agent_id.as_str(), conversation.queue_id.as_deref()), ("planner", Some("default")));
        assert_eq!((conversation.provider_id.as_str(), conversation.model.as_str(), conversation.effort), ("demo", "demo-echo", Effort::from_key("high").unwrap()));

        let mut unknown = command(None, "demo", "demo-echo", "oi");
        unknown.queue_id = Some("nao-existe".into());
        assert!(matches!(service.send(unknown), Err(AppError::NotFound(_))));
    }

    #[tokio::test]
    async fn rejects_blank_message() {
        let result = service().send(command(None, "demo", "demo-echo", "   "));
        assert!(matches!(result, Err(AppError::InvalidParams(_))));
    }

    /// Provedor de CLI sem login: não responde, e o erro diz o que falta.
    struct LoggedOutProvider;

    #[async_trait::async_trait]
    impl LlmProvider for LoggedOutProvider {
        fn id(&self) -> &str {
            "cli"
        }

        fn info(&self) -> crate::domain::provider::ProviderInfo {
            crate::domain::provider::ProviderInfo {
                id: "cli".into(),
                name: "CLI".into(),
                vendor: "Teste".into(),
                status: crate::domain::provider::ProviderStatus::NeedsConfiguration,
                status_detail: Some("Faça login (comando cli login).".into()),
                account: None,
                requires_account: true,
                models: vec![crate::domain::provider::ModelInfo::new("m", "M")],
            }
        }

        async fn stream_chat(&self, _: ChatRequest, _: &dyn TokenSink, _: &CancelSignal) -> Result<ChatOutcome, String> {
            unreachable!("sem login não chega a responder")
        }
    }

    #[tokio::test]
    async fn rejects_provider_whose_account_is_not_ready() {
        let result = service_with(vec![Arc::new(LoggedOutProvider)]).send(command(None, "cli", "m", "oi"));
        let expected = "CLI não está pronto. Faça login (comando cli login). Confira em Configurações > Provedores.";
        assert!(matches!(result, Err(AppError::ProviderUnavailable(ref m)) if m == expected), "{result:?}");
    }

    /// Provedor de CLI que saiu da conta por fora do app: a resposta falha e a conferência seguinte acha o logout.
    #[derive(Default)]
    struct SignedOutMidwayProvider {
        logged_out: std::sync::atomic::AtomicBool,
    }

    #[async_trait::async_trait]
    impl LlmProvider for SignedOutMidwayProvider {
        fn id(&self) -> &str {
            "cli"
        }

        fn info(&self) -> crate::domain::provider::ProviderInfo {
            let logged_out = self.logged_out.load(std::sync::atomic::Ordering::SeqCst);
            crate::domain::provider::ProviderInfo {
                id: "cli".into(),
                name: "CLI".into(),
                vendor: "Teste".into(),
                status: if logged_out { crate::domain::provider::ProviderStatus::NeedsConfiguration } else { crate::domain::provider::ProviderStatus::Ready },
                status_detail: None,
                account: None,
                requires_account: true,
                models: vec![crate::domain::provider::ModelInfo::new("m", "M")],
            }
        }

        async fn refresh(&self) -> Result<(), String> {
            self.logged_out.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }

        async fn stream_chat(&self, _: ChatRequest, _: &dyn TokenSink, _: &CancelSignal) -> Result<ChatOutcome, String> {
            Err("Not logged in".into())
        }
    }

    #[tokio::test]
    async fn a_failed_reply_rechecks_the_provider_account() {
        let provider = Arc::new(SignedOutMidwayProvider::default());
        let service = service_with(vec![provider.clone()]);
        service.send(command(None, "cli", "m", "oi")).unwrap();
        for _ in 0..500 {
            if provider.info().status != crate::domain::provider::ProviderStatus::Ready {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("o provedor não foi conferido depois da falha");
    }

    #[tokio::test]
    async fn rejects_model_from_another_provider() {
        let result = service().send(command(None, "demo", "gpt-5", "oi"));
        assert!(matches!(result, Err(AppError::InvalidParams(_))));
    }

    /// Provedor de teste: responde ao chat e, no pedido de título, devolve "sem assunto" enquanto a conversa só tem um "oi".
    struct TitleProvider;

    #[async_trait::async_trait]
    impl LlmProvider for TitleProvider {
        fn id(&self) -> &str {
            "titulos"
        }

        fn info(&self) -> crate::domain::provider::ProviderInfo {
            crate::domain::provider::ProviderInfo {
                id: "titulos".into(),
                name: "Títulos".into(),
                vendor: "Teste".into(),
                status: crate::domain::provider::ProviderStatus::Ready,
                status_detail: None,
                account: None,
                requires_account: false,
                models: vec![crate::domain::provider::ModelInfo::new("grande", "Grande")],
            }
        }

        fn utility_model(&self, _: &str) -> Option<String> {
            Some("barato".into())
        }

        async fn stream_chat(&self, request: ChatRequest, sink: &dyn TokenSink, _: &CancelSignal) -> Result<ChatOutcome, String> {
            let reply = if request.model == "barato" {
                let transcript = format!("{:?}", request.messages);
                if transcript.contains("cache") { "Título: \"Cache do histórico\"." } else { "SEM_ASSUNTO" }
            } else {
                "resposta"
            };
            sink.push(reply);
            Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: Vec::new(), usage: Default::default() })
        }
    }

    async fn settle() {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }

    #[tokio::test]
    async fn title_is_generated_once_the_conversation_has_a_subject() {
        let catalog = Arc::new(CatalogService::new(vec![Arc::new(TitleProvider)]));
        let agents = Arc::new(AgentService::new(default_agents, catalog.clone(), Arc::new(InMemoryAgentRepository::default())));
        let agents_md = Arc::new(AgentsMdService::new(catalog.clone(), Arc::new(InMemoryAgentsMdRepository::default())));
        let repository = Arc::new(SqliteConversationRepository::open_in_memory());
        let service = ChatService::new(catalog, agents, agents_md, repository.clone(), repository, Arc::new(SilentPublisher), ToolHub::offline());

        let first = service.send(command(None, "titulos", "grande", "oi")).unwrap();
        settle().await;
        let conversation = service.get_conversation(&first.conversation_id).unwrap().conversation;
        assert_eq!(conversation.title, "oi", "sem assunto: fica o provisório");

        service.send(command(Some(first.conversation_id.clone()), "titulos", "grande", "quero um cache para o histórico")).unwrap();
        settle().await;
        let conversation = service.get_conversation(&first.conversation_id).unwrap().conversation;
        assert_eq!(conversation.title, "Cache do histórico");
        assert_eq!(conversation.title_source, crate::domain::conversation::TitleSource::Generated);
    }

    #[tokio::test]
    async fn rename_validates_and_survives_reload() {
        let service = service();
        let receipt = service.send(command(None, "demo", "demo-echo", "primeira")).unwrap();
        assert!(matches!(service.rename_conversation(&receipt.conversation_id, "  "), Err(AppError::RuleViolated(_))));
        assert_eq!(service.get_conversation(&receipt.conversation_id).unwrap().conversation.title, "primeira");

        let summary = service.rename_conversation(&receipt.conversation_id, "Plano da Fase 2").unwrap();
        assert_eq!(summary.title, "Plano da Fase 2");
        assert_eq!(service.search_conversations("fase").unwrap()[0].conversation_id, receipt.conversation_id);
        assert!(matches!(service.rename_conversation("inexistente", "x"), Err(AppError::NotFound(_))));
    }

    #[test]
    fn finish_reason_maps_the_stop_reason() {
        assert_eq!(finish_reason(StopReason::MaxTokens), FinishReason::Length);
    }

    #[tokio::test]
    async fn sends_attachments_once_and_opens_long_conversations_in_pages() {
        use base64::Engine;
        use crate::application::attachment_service::AttachmentService;
        let catalog = Arc::new(CatalogService::new(all_providers(&std::env::temp_dir().join("orquestra-testes"), true)));
        let agents = Arc::new(AgentService::new(default_agents, catalog.clone(), Arc::new(InMemoryAgentRepository::default())));
        let agents_md = Arc::new(AgentsMdService::new(catalog.clone(), Arc::new(InMemoryAgentsMdRepository::default())));
        let repository = Arc::new(SqliteConversationRepository::open_in_memory());
        let service = ChatService::new(catalog, agents, agents_md, repository.clone(), repository.clone(), Arc::new(SilentPublisher), ToolHub::offline());
        let uploads = AttachmentService::new(repository);

        let pdf = uploads.add("relatório.pdf", &base64::engine::general_purpose::STANDARD.encode(b"%PDF-1.7 conteudo")).unwrap();
        let mut only_file = command(None, "demo", "demo-echo", "  ");
        only_file.attachment_ids = vec![pdf.id.clone(), pdf.id.clone()];
        let receipt = service.send(only_file).unwrap();
        let conversation = service.get_conversation(&receipt.conversation_id).unwrap().conversation;
        assert_eq!(conversation.title, "relatório.pdf", "só com anexo, o título vem do arquivo");
        assert_eq!(conversation.messages[0].attachments, vec![pdf.clone()], "repetido no pedido conta uma vez");
        assert!(!uploads.discard(&pdf.id).unwrap(), "anexo enviado não sai pelo compositor");
        service.cancel(&receipt.conversation_id);
        settle().await;

        let mut reused = command(Some(receipt.conversation_id.clone()), "demo", "demo-echo", "de novo");
        reused.attachment_ids = vec![pdf.id];
        assert!(matches!(service.send(reused), Err(AppError::InvalidParams(_))), "o mesmo anexo não vai em duas mensagens");

        for index in 0..30 {
            service.send(command(Some(receipt.conversation_id.clone()), "demo", "demo-echo", &format!("pergunta {index}"))).unwrap();
            service.cancel(&receipt.conversation_id);
            settle().await;
        }
        let view = service.get_conversation(&receipt.conversation_id).unwrap();
        assert_eq!(view.conversation.messages.len(), MESSAGE_PAGE_SIZE);
        assert!(view.has_older_messages);
        let older = service.older_messages(&receipt.conversation_id, &view.conversation.messages[0].id, None).unwrap();
        assert_eq!(older.messages.len(), 62 - MESSAGE_PAGE_SIZE);
        assert!(!older.has_older_messages);
        assert_eq!(older.messages[0].attachments.len(), 1, "a página traz os anexos de cada mensagem");
        assert!(service.older_messages(&receipt.conversation_id, "outra", None).is_err());
    }

    #[tokio::test]
    async fn allows_only_one_stream_per_conversation() {
        let service = service();
        let receipt = service.send(command(None, "demo", "demo-echo", "primeira")).unwrap();
        let second = service.send(command(Some(receipt.conversation_id.clone()), "demo", "demo-echo", "segunda"));
        assert!(matches!(second, Err(AppError::InvalidParams(_))));

        assert!(service.cancel(&receipt.conversation_id));
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let conversation = service.get_conversation(&receipt.conversation_id).unwrap().conversation;
        let assistant = conversation.messages.last().unwrap();
        assert_eq!(assistant.status, MessageStatus::Cancelled);
        assert!(service.send(command(Some(receipt.conversation_id), "demo", "demo-echo", "terceira")).is_ok());
    }

    #[tokio::test]
    async fn keeps_effort_permission_mode_and_context_usage_of_the_conversation() {
        let service = service();
        let mut first = command(None, "demo", "demo-echo", "oi");
        first.effort = Effort::from_key("high").unwrap();
        first.permission_mode = PermissionMode::Plan;
        let receipt = service.send(first).unwrap();
        let view = loop {
            let view = service.get_conversation(&receipt.conversation_id).unwrap();
            if view.conversation.messages.iter().all(|m| m.status != MessageStatus::Streaming) {
                break view;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        };
        let conversation = view.conversation;
        assert_eq!((conversation.effort.clone(), conversation.permission_mode), (Effort::from_key("high").unwrap(), PermissionMode::Plan));
        let reply = &conversation.messages[1].content;
        assert!(reply.contains("Esforço pedido: `high`"), "o provedor recebe o esforço: {reply}");
        let used = conversation.context_tokens.expect("a resposta mede o contexto");
        assert!(used > 0);
        assert_eq!(conversation.summary().context_tokens, Some(used));
    }

    /// Provedor de teste instantâneo para a orquestração. Modelos: "aprova" e "reprova" votam sempre igual; "muda" reprova
    /// na avaliação e aprova no debate; "falha" responde com erro; "espera" só termina quando cancelado. Quem não decide
    /// (plano, implementação) só responde.
    struct Judges;

    #[async_trait::async_trait]
    impl LlmProvider for Judges {
        fn id(&self) -> &str {
            "teste"
        }
        fn info(&self) -> crate::domain::provider::ProviderInfo {
            crate::domain::provider::ProviderInfo {
                id: "teste".into(),
                name: "Teste".into(),
                vendor: "Orquestra".into(),
                status: crate::domain::provider::ProviderStatus::Ready,
                status_detail: None,
                account: None,
                requires_account: false,
                models: [
                    "aprova", "reprova", "muda", "falha", "espera", "planeja", "confere", "bloqueia", "decide", "resolve", "pronto", "amplia",
                    "precisa", "publica",
                ]
                    .iter().map(|id| ModelInfo::new(id, id)).collect(),
            }
        }
        async fn stream_chat(&self, request: ChatRequest, sink: &dyn TokenSink, cancel: &CancelSignal) -> Result<ChatOutcome, String> {
            match request.model.as_str() {
                "falha" => return Err("falha simulada".into()),
                // Planejador que escolhe o repositório; ele lê as pastas raiz, ainda sem cópia.
                "planeja" if request.workspace.extra_folders.is_empty() || request.workspace.folder.is_some() => {
                    return Err("o Planejador devia receber as pastas raiz".into())
                }
                "planeja" => {
                    let text = "Plano\n```repositories\n[{\"project\": \"cloud/caixa\", \"branch\": \"feature/CLOUD-1\"}]\n```";
                    sink.push(text);
                    let usage = crate::application::ports::TokenUsage { input_tokens: 10, output_tokens: 5 };
                    return Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: vec![crate::application::ports::ContentBlock::Text(text.into())], usage });
                }
                // Depois do plano, o agente trabalha na cópia isolada.
                "confere" if !request.workspace.folder.as_ref().is_some_and(|folder| folder.to_string_lossy().contains(".orquestra")) => {
                    return Err("o agente devia trabalhar na cópia isolada".into())
                }
                // Na publicação, o padrão de commit e de MR vem das instruções gerais (AGENTS.md); sem o YouTrack conectado (o
                // ToolHub dos testes não tem credenciais), o roteiro nem fala do comentário na tarefa.
                "confere"
                    if request.system_prompt.as_deref().is_some_and(|s| {
                        let follows_agents_md = s.contains("padrão de commit das instruções gerais");
                        s.contains("agora é publicado") && (!follows_agents_md || s.contains("add_issue_comment"))
                    }) =>
                {
                    return Err("a publicação devia apontar o padrão do AGENTS.md, sem o comentário no YouTrack desconectado".into())
                }
                "espera" => {
                    cancel.cancelled().await;
                    return Ok(ChatOutcome::cancelled(Vec::new()));
                }
                // Planejador sem dúvidas para o usuário, quando a fila pede a linha do plano.
                "pronto" if request.system_prompt.as_deref().is_some_and(|s| s.contains("`PLANO: PRONTO`")) => {
                    let text = "Plano claro, sem decisões para o usuário.\nPLANO: PRONTO";
                    sink.push(text);
                    let usage = crate::application::ports::TokenUsage { input_tokens: 10, output_tokens: 5 };
                    return Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: vec![crate::application::ports::ContentBlock::Text(text.into())], usage });
                }
                _ => {}
            }
            // Bloqueios: o Desenvolvedor "bloqueia" até ler a decisão; quem resolve "decide" pergunta ao usuário até ter a
            // resposta, e "resolve" sempre devolve ao Desenvolvedor.
            let history: String = request
                .messages
                .iter()
                .flat_map(|m| &m.content)
                .filter_map(|block| match block {
                    crate::application::ports::ContentBlock::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            let system_prompt = request.system_prompt.as_deref().unwrap_or_default();
            // Escopo ampliado na resolução: o Desenvolvedor "precisa" da cópia de ana/pessoal; quem resolve "amplia" a tarefa
            // com o repositório (no plano, só cloud/caixa).
            let widened = match request.model.as_str() {
                "amplia" if system_prompt.contains("mandou para você decidir") => Some(
                    "Inclua ana/pessoal.\n```repositories\n[{\"project\": \"cloud/caixa\", \"branch\": \"feature/CLOUD-1\"}, \
                     {\"project\": \"ana/pessoal\", \"branch\": \"feature/CLOUD-1\"}]\n```\nBLOQUEIO: RESOLVIDO",
                ),
                "amplia" => Some("Plano\n```repositories\n[{\"project\": \"cloud/caixa\", \"branch\": \"feature/CLOUD-1\"}]\n```"),
                "precisa" if system_prompt.contains("## Bloqueios") && !system_prompt.contains("ana/pessoal:") => {
                    Some("falta a cópia de ana/pessoal\nBLOQUEIO: ENCONTRADO")
                }
                _ => None,
            };
            if let Some(text) = widened {
                sink.push(text);
                let usage = crate::application::ports::TokenUsage { input_tokens: 10, output_tokens: 5 };
                return Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: vec![crate::application::ports::ContentBlock::Text(text.into())], usage });
            }
            let blocker_reply = match request.model.as_str() {
                "bloqueia" if system_prompt.contains("## Bloqueios") && !history.contains("siga pela view") => {
                    Some("falta a tabela de fornecedores\nBLOQUEIO: ENCONTRADO")
                }
                "decide" if system_prompt.contains("mandou para você decidir") && history.contains("use a view") => {
                    Some("siga pela view de fornecedores\nBLOQUEIO: RESOLVIDO")
                }
                "decide" if system_prompt.contains("mandou para você decidir") => Some("Qual tabela devo usar?\nBLOQUEIO: PERGUNTAR"),
                "resolve" if system_prompt.contains("mandou para você decidir") => Some("insista\nBLOQUEIO: RESOLVIDO"),
                // Escolhido pelo usuário para resolver (ex.: o Publicador publica a dependência) e devolve ao Desenvolvedor.
                "publica" if system_prompt.contains("o usuário escolheu você para resolvê-lo") => {
                    Some("MR da venda aberto, versão 1.2.0-SNAPSHOT.3: siga pela view\nBLOQUEIO: RESOLVIDO")
                }
                _ => None,
            };
            if let Some(text) = blocker_reply {
                sink.push(text);
                let usage = crate::application::ports::TokenUsage { input_tokens: 10, output_tokens: 5 };
                return Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: vec![crate::application::ports::ContentBlock::Text(text.into())], usage });
            }
            let system = request.system_prompt.unwrap_or_default();
            let debating = system.contains("voto final");
            let approves = match request.model.as_str() {
                "aprova" | "confere" | "pronto" => true,
                "muda" => debating,
                _ => false,
            };
            let mut text = format!("resposta de {}", request.model);
            // Sem dúvidas para o usuário, quando a fila pede a linha do resultado.
            if request.model == "pronto" && system.contains("`RESULTADO: PRONTO`") {
                text.push_str("\nRESULTADO: PRONTO");
            }
            if system.contains(crate::domain::orchestration::VERDICT_PREFIX) {
                text.push_str(if approves { "\nVEREDITO: APROVADO" } else { "\nVEREDITO: REPROVADO" });
            }
            sink.push(&text);
            let usage = crate::application::ports::TokenUsage { input_tokens: 10, output_tokens: 5 };
            Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: vec![crate::application::ports::ContentBlock::Text(text)], usage })
        }
    }

    fn queue_service() -> ChatService {
        let mut providers = all_providers(&std::env::temp_dir().join("orquestra-testes"), true);
        providers.push(Arc::new(Judges));
        let catalog = Arc::new(CatalogService::new(providers));
        let agents = Arc::new(AgentService::new(default_agents, catalog.clone(), Arc::new(InMemoryAgentRepository::default())));
        let agents_md = Arc::new(AgentsMdService::new(catalog.clone(), Arc::new(InMemoryAgentsMdRepository::default())));
        let repository = Arc::new(SqliteConversationRepository::open_in_memory());
        ChatService::new(catalog, agents, agents_md, repository.clone(), repository, Arc::new(SilentPublisher), ToolHub::offline())
    }

    fn judge(model: &str) -> ModelRef {
        ModelRef { provider_id: "teste".into(), model: model.into(), effort: Effort::default() }
    }

    /// Fila padrão com todos os agentes no provedor de teste; o Testador e os juízes como indicado.
    fn configure_queue(service: &ChatService, tester: &str, judges: &[&str]) {
        for id in ["planner", "developer"] {
            service.agents.set_models(id, vec![judge("aprova")]).unwrap();
        }
        service.agents.set_models("tester", vec![judge(tester)]).unwrap();
        service.agents.set_models("reviewer", judges.iter().map(|m| judge(m)).collect()).unwrap();
    }

    /// Pedido na fila padrão, com o Eco como LLM do Orquestrador (ele decide pelas palavras do pedido).
    fn queue_command(conversation_id: Option<String>, content: &str) -> SendMessageCommand {
        use crate::domain::recovery::{ModelChoice, OrchestratorLlm};
        let mut command = command(conversation_id, "demo", "demo-echo", content);
        command.queue_id = Some("default".into());
        command.orchestrator = Some(OrchestratorLlm { model: Some(ModelChoice { provider_id: "demo".into(), model: "demo-echo".into() }), effort: None });
        command
    }

    /// Espera a execução sair de "rodando" (e a conversa ficar livre para a próxima mensagem).
    async fn settled_run(service: &ChatService, conversation_id: &str) -> Conversation {
        for _ in 0..500 {
            let conversation = service.repository.get(conversation_id).unwrap().unwrap();
            let is_running = conversation.run.as_ref().is_some_and(|r| r.status == crate::domain::orchestration::RunStatus::Running);
            if !is_running && !service.running.lock().unwrap().contains_key(conversation_id) {
                return conversation;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("a execução da fila não terminou");
    }

    fn steps(conversation: &Conversation) -> Vec<(&str, &str)> {
        conversation
            .messages
            .iter()
            .filter_map(|m| Some((m.step?.key(), m.verdict.map_or("-", |v| v.key()))))
            .collect()
    }

    #[tokio::test]
    async fn queue_stops_for_the_plan_and_the_panel_debates_to_a_majority() {
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova", "muda", "reprova"]);

        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        assert_eq!(receipt.assistant_message_id, None, "as respostas da fila chegam por message.created");
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::AwaitingPlanApproval);
        assert_eq!(steps(&conversation), vec![("plan", "-")]);

        // Ajuste no plano: o Planejador refaz e a fila continua esperando a aprovação.
        service.send(queue_command(Some(receipt.conversation_id.clone()), "inclua testes")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::AwaitingPlanApproval);
        assert_eq!(steps(&conversation), vec![("plan", "-"), ("plan", "-")]);

        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::Approved, 0));
        // Avaliação: 1 de 3 aprova; no debate o juiz "muda" passa a aprovar e a maioria (2 de 3) aprova.
        assert_eq!(
            steps(&conversation)[2..],
            [
                ("implementation", "-"),
                ("test", "approved"),
                ("judgeReview", "approved"),
                ("judgeReview", "rejected"),
                ("judgeReview", "rejected"),
                ("judgeDebate", "approved"),
                ("judgeDebate", "approved"),
                ("judgeDebate", "rejected"),
                ("verdict", "approved"), ("delivery", "-"),
            ]
        );
        let agents: Vec<&str> = conversation.messages.iter().filter_map(|m| m.agent_id.as_deref()).collect();
        assert_eq!(agents[..4], ["planner", "planner", "developer", "tester"]);
        assert!(service.approve_plan(&receipt.conversation_id, &[]).await.is_err(), "não há mais plano esperando");
    }

    #[tokio::test]
    async fn rejections_return_until_the_queue_needs_the_user() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::DEFAULT_UNATTENDED_RETURNS;
        use crate::domain::recovery::RecoveryChoice;
        let service = queue_service();
        configure_queue(&service, "reprova", &["aprova"]);

        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::AwaitingRecovery, DEFAULT_UNATTENDED_RETURNS));
        let attempts = usize::from(DEFAULT_UNATTENDED_RETURNS) + 1;
        let count = |step: &str| steps(&conversation).iter().filter(|(s, _)| *s == step).count();
        // As notas do Orquestrador levam a etapa de quem reprovou.
        assert_eq!((count("implementation"), count("test")), (attempts, attempts + usize::from(DEFAULT_UNATTENDED_RETURNS)));
        assert_eq!(count("judgeReview"), 0, "o Revisor não chega a atuar com o Testador reprovando");

        // Encerrada, uma nova mensagem começa outra execução, do Planejador.
        service.resolve_recovery(&receipt.conversation_id, RecoveryChoice::End).await.unwrap();
        service.send(queue_command(Some(receipt.conversation_id.clone()), "tente de outro jeito")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let new_run = conversation.run.as_ref().unwrap();
        assert_ne!(new_run.id, run.id);
        assert_eq!((new_run.status, new_run.developer_returns), (RunStatus::AwaitingPlanApproval, 0));
    }

    /// Fila padrão sem a parada do plano e com o "Quando der errado" pedido.
    fn set_recovery(service: &ChatService, recovery: crate::domain::queue::RecoveryMode) {
        use crate::domain::queue::{PlanApproval, QueueFlow};
        service.agents.set_queue_flow("default", QueueFlow { plan_approval: PlanApproval::Never, recovery, ..QueueFlow::default() }).unwrap();
    }

    #[tokio::test]
    async fn with_the_orchestrator_a_rejection_goes_to_whom_it_picks_and_after_some_rounds_the_queue_waits_for_the_user() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::DEFAULT_UNATTENDED_RETURNS;
        use crate::domain::queue::RecoveryMode;
        use crate::domain::recovery::{RecoveryChoice, Trouble};
        let service = queue_service();
        configure_queue(&service, "reprova", &["aprova"]);
        set_recovery(&service, RecoveryMode::Orchestrator);

        // O Eco manda replanejar: cada reprovação do Testador volta ao Planejador, e o plano passa pela parada dele (aqui, nunca).
        let receipt = service.send(queue_command(None, "crie a função e replaneje")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::AwaitingRecovery, DEFAULT_UNATTENDED_RETURNS));
        let attempts = usize::from(DEFAULT_UNATTENDED_RETURNS) + 1;
        let count = |step: (&str, &str)| steps(&conversation).iter().filter(|s| **s == step).count();
        assert_eq!((count(("plan", "-")), count(("test", "rejected"))), (attempts, attempts), "{:?}", steps(&conversation));
        let notes: Vec<&str> = conversation.messages.iter().map(|m| m.content.as_str()).filter(|c| c.starts_with("Orquestrador:")).collect();
        assert_eq!(notes.len(), usize::from(DEFAULT_UNATTENDED_RETURNS), "{notes:?}");
        assert!(notes[0].contains("Testador reprovou → Planejador") && notes[0].ends_with("(volta 1)"), "{}", notes[0]);

        // Depois das voltas seguidas, a fila espera o usuário com o que o Orquestrador recomendaria e quem mais pode refazer.
        let pending = run.pending_recovery.clone().unwrap();
        assert_eq!((pending.trouble, pending.agent_id.as_str()), (Trouble::Rejected, "tester"));
        assert_eq!(pending.suggestion.as_ref().map(|s| s.agent_id.as_str()), Some("planner"));
        assert_eq!(pending.candidate_ids, ["planner", "developer"], "quem veio antes de quem reprovou");
        assert_eq!(pending.reason, "O trabalho já foi refeito 3 vezes seguidas sem você.");

        // O usuário decide: a contagem recomeça e a fila dá outras voltas antes de esperar de novo.
        let to = |agent_id: &str| RecoveryChoice::SendTo { agent_id: agent_id.into() };
        assert!(service.resolve_recovery(&receipt.conversation_id, to("reviewer")).await.is_err(), "quem não pode refazer");
        service.resolve_recovery(&receipt.conversation_id, to("developer")).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::AwaitingRecovery, 2 * DEFAULT_UNATTENDED_RETURNS + 1));

        // Esperar sobrevive a reabrir; encerrar deixa a execução reprovada (uma mensagem continua dali).
        service.close_interrupted_replies().unwrap();
        let ended = service.resolve_recovery(&receipt.conversation_id, RecoveryChoice::End).await.unwrap();
        assert_eq!((ended.status, ended.pending_recovery), (RunStatus::Rejected, None));
        assert!(service.resolve_recovery(&receipt.conversation_id, RecoveryChoice::End).await.is_err(), "nada mais esperando");
    }

    #[tokio::test]
    async fn asking_first_the_queue_waits_and_the_user_follows_the_suggestion_or_writes_to_whom_redoes() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::RecoveryMode;
        use crate::domain::recovery::RecoveryChoice;
        let service = queue_service();
        configure_queue(&service, "reprova", &["aprova"]);
        set_recovery(&service, RecoveryMode::AskFirst);

        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::AwaitingRecovery, 0), "a primeira reprovação já espera");
        let pending = run.pending_recovery.as_ref().unwrap();
        assert_eq!(pending.suggestion.as_ref().map(|s| (s.agent_id.as_str(), s.reason.as_str())), Some(("developer", "Eco: o problema é da implementação.")));
        let rejection = conversation.messages.iter().find(|m| m.id == pending.message_id).unwrap();
        assert_eq!(rejection.agent_id.as_deref(), Some("tester"), "o cartão fica abaixo da reprovação");

        // Uma mensagem orienta quem refaz (o sugerido): conta uma volta e a fila espera de novo na próxima reprovação.
        service.send(queue_command(Some(receipt.conversation_id.clone()), "corrija a validação")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns, run.id.as_str()), (RunStatus::AwaitingRecovery, 1, receipt_run(&conversation)));

        // Escolher no cartão também conta uma volta, e a próxima reprovação ainda espera.
        let to = |agent_id: &str| RecoveryChoice::SendTo { agent_id: agent_id.into() };
        service.resolve_recovery(&receipt.conversation_id, to("developer")).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().developer_returns, 2);
        service.resolve_recovery(&receipt.conversation_id, to("planner")).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::AwaitingRecovery, 3));
        let implementations = steps(&conversation).iter().filter(|(s, _)| *s == "implementation").count();
        assert_eq!(implementations, 4);
    }

    fn receipt_run(conversation: &Conversation) -> &str {
        conversation.run.as_ref().unwrap().id.as_str()
    }

    #[tokio::test]
    async fn without_an_answer_from_the_orchestrator_the_queue_waits_and_a_message_goes_to_the_developer() {
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        configure_queue(&service, "reprova", &["aprova"]);
        set_recovery(&service, crate::domain::queue::RecoveryMode::Orchestrator);

        let receipt = service.send(queue_command(None, "crie a função e falhe a recuperação")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.developer_returns), (RunStatus::AwaitingRecovery, 0));
        let pending = run.pending_recovery.as_ref().unwrap();
        assert_eq!((pending.suggestion.clone(), pending.message_target()), (None, Some("developer")));
        assert!(pending.reason.contains("fora do formato"), "o motivo da falha aparece: {}", pending.reason);

        service.send(queue_command(Some(receipt.conversation_id.clone()), "corrija e falhe a recuperação")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(steps(&conversation).iter().filter(|(step, _)| *step == "implementation").count(), 2);
    }

    #[tokio::test]
    async fn with_the_orchestrator_a_blocker_goes_to_whom_it_picks_and_ending_leaves_the_run_blocked() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::DEFAULT_UNATTENDED_RETURNS;
        use crate::domain::queue::RecoveryMode;
        use crate::domain::recovery::{RecoveryChoice, Trouble};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        service.agents.set_models("planner", vec![judge("resolve")]).unwrap();
        service.agents.set_models("developer", vec![judge("bloqueia")]).unwrap();
        set_recovery(&service, RecoveryMode::Orchestrator);

        let receipt = service.send(queue_command(None, "liste os fornecedores")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.blocker_returns), (RunStatus::AwaitingRecovery, DEFAULT_UNATTENDED_RETURNS), "{:?}", steps(&conversation));
        let resolutions = steps(&conversation).iter().filter(|(s, _)| *s == "blockerResolution").count();
        assert_eq!(resolutions, usize::from(DEFAULT_UNATTENDED_RETURNS));
        assert!(conversation.messages.iter().any(|m| m.content.starts_with("Orquestrador: o bloqueio de Desenvolvedor vai a Planejador")));
        let pending = run.pending_recovery.as_ref().unwrap();
        assert_eq!((pending.trouble, pending.agent_id.as_str()), (Trouble::Blocked, "developer"));

        let ended = service.resolve_recovery(&receipt.conversation_id, RecoveryChoice::End).await.unwrap();
        assert_eq!(ended.status, RunStatus::Blocked);
    }

    #[tokio::test]
    async fn a_blocker_goes_to_the_planner_who_asks_the_user_and_then_returns_to_the_developer() {
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        service.agents.set_models("planner", vec![judge("decide")]).unwrap();
        service.agents.set_models("developer", vec![judge("bloqueia")]).unwrap();

        let receipt = service.send(queue_command(None, "liste os fornecedores")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.blocker_returns, run.blocker_resolver_id.as_deref()), (RunStatus::AwaitingBlockerAnswer, 1, Some("planner")));
        assert_eq!(
            steps(&conversation),
            vec![("plan", "-"), ("implementation", "-"), ("implementation", "-"), ("blockerResolution", "-")],
            "a nota do Orquestrador vem depois do bloqueio"
        );

        // A pergunta espera a resposta mesmo depois de fechar o app.
        service.close_interrupted_replies().unwrap();
        assert_eq!(service.get_conversation(&receipt.conversation_id).unwrap().conversation.run.unwrap().status, RunStatus::AwaitingBlockerAnswer);

        // A resposta volta para o Planejador, que devolve ao Desenvolvedor; daí a fila segue sem gastar volta.
        service.send(queue_command(Some(receipt.conversation_id.clone()), "use a view")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let answered = conversation.run.as_ref().unwrap();
        assert_eq!(answered.id, run.id, "a resposta continua a mesma execução");
        assert_eq!((answered.status, answered.developer_returns, answered.has_open_blocker), (RunStatus::Approved, 0, false));
        assert_eq!(
            steps(&conversation)[4..],
            [("blockerResolution", "-"), ("implementation", "-"), ("test", "approved"), ("judgeReview", "approved"), ("verdict", "approved"), ("delivery", "-")]
        );
        assert!(service.dismiss_blocker(&receipt.conversation_id).await.is_err(), "não há bloqueio esperando");
    }

    #[tokio::test]
    async fn a_repository_added_when_resolving_a_blocker_gets_its_copy_before_the_developer_resumes() {
        use crate::application::repository_service::tests::{FakeWorkspace, Settings};
        use crate::application::repository_service::RepositoryService;
        use crate::domain::orchestration::RunStatus;

        let root = std::env::temp_dir().join(format!("orquestra-fila-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let workspace = Arc::new(FakeWorkspace::default());
        let repositories = Arc::new(RepositoryService::new(Arc::new(Settings::default()), workspace.clone()));
        repositories.set_roots(&[root.display().to_string()]).await.unwrap();
        let service = queue_service().with_repositories(repositories);
        service.agents.set_models("planner", vec![judge("amplia")]).unwrap();
        service.agents.set_models("developer", vec![judge("precisa")]).unwrap();
        for id in ["tester", "reviewer"] {
            service.agents.set_models(id, vec![judge("confere")]).unwrap();
        }

        let receipt = service.send(queue_command(None, "ajuste o caixa")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.clone().unwrap();
        assert_eq!(run.status, RunStatus::Approved, "{:?}", conversation.messages.last().map(|m| &m.content));
        let projects: Vec<_> = run.repositories.iter().map(|r| (r.project.as_str(), r.branch.as_str())).collect();
        assert_eq!(projects, [("cloud/caixa", "feature/CLOUD-1"), ("ana/pessoal", "feature/CLOUD-1")]);
        let opened: Vec<String> = workspace.opened.lock().unwrap().iter().map(|(repository, _, _)| repository.clone()).collect();
        assert_eq!(opened.len(), 2, "a cópia nova abriu, e a do caixa não abriu de novo: {opened:?}");
        assert_eq!(
            steps(&conversation)[..5],
            [("plan", "-"), ("implementation", "-"), ("implementation", "-"), ("blockerResolution", "-"), ("implementation", "-")],
            "depois da resolução, o Desenvolvedor retoma já com a cópia nova"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn the_demo_simulates_a_blocker_until_the_user_answers() {
        use crate::adapters::outbound::providers::demo::DEMO_BLOCKER_TRIGGER;
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        let demo = vec![ModelRef { provider_id: "demo".into(), model: "demo-echo".into(), effort: Effort::default() }];
        for id in ["planner", "developer", "tester", "reviewer"] {
            service.agents.set_models(id, demo.clone()).unwrap();
        }
        let receipt = service.send(queue_command(None, &format!("crie a função e {DEMO_BLOCKER_TRIGGER}"))).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.unwrap().status, RunStatus::AwaitingBlockerAnswer);
        service.send(queue_command(Some(receipt.conversation_id.clone()), "siga a primeira")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.unwrap().status, RunStatus::Approved);
    }

    #[tokio::test]
    async fn repeated_blockers_need_the_user_and_a_waiting_blocker_can_be_dismissed() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::DEFAULT_UNATTENDED_RETURNS;
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        service.agents.set_models("planner", vec![judge("resolve")]).unwrap();
        service.agents.set_models("developer", vec![judge("bloqueia")]).unwrap();

        let receipt = service.send(queue_command(None, "liste os fornecedores")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.status, run.blocker_returns), (RunStatus::AwaitingRecovery, DEFAULT_UNATTENDED_RETURNS));
        let implementations = steps(&conversation).iter().filter(|(step, _)| *step == "implementation").count();
        assert_eq!(implementations, 2 * usize::from(DEFAULT_UNATTENDED_RETURNS) + 1, "quatro avisos de bloqueio e três notas do Orquestrador");
        service.resolve_recovery(&receipt.conversation_id, crate::domain::recovery::RecoveryChoice::End).await.unwrap();

        // Com quem pergunta, a execução parada pode ser encerrada pelo usuário.
        service.agents.set_models("planner", vec![judge("decide")]).unwrap();
        service.send(queue_command(Some(receipt.conversation_id.clone()), "de novo")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        let dismissed = service.dismiss_blocker(&receipt.conversation_id).await.unwrap();
        assert_eq!(dismissed.status, RunStatus::Cancelled);
        assert!(service.dismiss_blocker(&receipt.conversation_id).await.is_err());
    }

    #[tokio::test]
    async fn in_an_ended_blocker_the_user_chooses_who_resolves_even_the_publisher() {
        use crate::domain::orchestration::{RunStatus, StepKind};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        service.agents.set_models("planner", vec![judge("resolve")]).unwrap();
        service.agents.set_models("developer", vec![judge("bloqueia")]).unwrap();
        service.agents.set_models("publisher", vec![judge("publica")]).unwrap();
        let receipt = service.send(queue_command(None, "liste os fornecedores")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        let blocked = service.resolve_recovery(&receipt.conversation_id, crate::domain::recovery::RecoveryChoice::End).await.unwrap();
        assert_eq!(blocked.status, RunStatus::Blocked);
        assert!(!blocked.agent_ids.iter().any(|id| id == "publisher"), "o Publicador não está no pedido");

        let to = |agent_id: &str, after: AfterRecipient| {
            let mut command = queue_command(Some(receipt.conversation_id.clone()), "publique a venda para gerar o snapshot");
            command.resume_agent_id = Some(agent_id.into());
            command.after_recipient = after;
            command
        };
        // O Desenvolvedor não resolve o próprio bloqueio; e, seguindo a fila, o Publicador não entra num pedido sem aprovação.
        assert!(matches!(service.send(to("developer", AfterRecipient::ResolveBlocker)), Err(AppError::RuleViolated(_))));
        assert!(matches!(service.send(to("publisher", AfterRecipient::FollowQueue)), Err(AppError::RuleViolated(_))));

        service.send(to("publisher", AfterRecipient::ResolveBlocker)).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.clone().unwrap();
        assert_eq!(run.status, RunStatus::Approved, "{:?}", conversation.messages.last().map(|m| &m.content));
        assert_eq!(run.id, blocked.id, "a mesma execução continua");
        assert_eq!((run.chosen_resolver_id.as_deref(), run.has_open_blocker), (None, false));
        assert_eq!(run.blocker_returns, blocked.blocker_returns, "a escolha do usuário não conta como volta");
        let resolution = conversation.messages.iter().rev().find(|m| m.step == Some(StepKind::BlockerResolution)).unwrap();
        assert_eq!(resolution.agent_id.as_deref(), Some("publisher"));
        let all_steps = steps(&conversation);
        let last_resolution = all_steps.iter().rposition(|(step, _)| *step == "blockerResolution").unwrap();
        assert_eq!(
            all_steps[last_resolution..],
            [
                ("blockerResolution", "-"),
                ("implementation", "-"),
                ("test", "approved"),
                ("judgeReview", "approved"),
                ("verdict", "approved"), ("delivery", "-")
            ],
            "o Desenvolvedor retoma depois dele e a fila segue"
        );
        assert!(!run.agent_ids.iter().any(|id| id == "publisher"), "o pedido segue sem o Publicador");
    }

    #[tokio::test]
    async fn the_run_survives_reopening_and_a_lone_judge_does_not_debate() {
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        configure_queue(&service, "aprova", &["muda"]);
        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;

        // O plano esperando aprovação continua depois de fechar o app (só as execuções rodando são canceladas).
        service.close_interrupted_replies().unwrap();
        let reopened = service.get_conversation(&receipt.conversation_id).unwrap().conversation;
        assert_eq!(reopened.run.unwrap().status, RunStatus::AwaitingPlanApproval);

        // Plano descartado: a execução termina cancelada, não dá mais para aprovar e a próxima mensagem começa outra.
        let discarded = service.discard_plan(&receipt.conversation_id).unwrap();
        assert_eq!(discarded.status, RunStatus::Cancelled);
        assert!(service.approve_plan(&receipt.conversation_id, &[]).await.is_err());
        assert!(service.discard_plan(&receipt.conversation_id).is_err());
        service.send(queue_command(Some(receipt.conversation_id.clone()), "outro pedido")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let new_run = conversation.run.unwrap();
        assert_ne!(new_run.id, discarded.id);
        assert_eq!(new_run.status, RunStatus::AwaitingPlanApproval);

        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        // Juiz único: sem debate; "muda" reprova na avaliação e o painel reprova.
        let judged: Vec<_> = steps(&conversation).into_iter().filter(|(s, _)| s.starts_with("judge") || *s == "verdict").collect();
        assert_eq!(judged[..2], [("judgeReview", "rejected"), ("verdict", "rejected")]);
        assert_eq!(conversation.run.unwrap().developer_returns, crate::domain::queue::DEFAULT_UNATTENDED_RETURNS);
    }

    fn streaming_messages(conversation: &Conversation) -> usize {
        conversation.messages.iter().filter(|m| m.status == MessageStatus::Streaming).count()
    }

    /// Espera o painel ter `count` mensagens de avaliação (os juízes começaram).
    async fn wait_for_judges(service: &ChatService, conversation_id: &str, count: usize) {
        for _ in 0..500 {
            let conversation = service.repository.get(conversation_id).unwrap().unwrap();
            if steps(&conversation).iter().filter(|(s, _)| *s == "judgeReview").count() >= count {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("os juízes não começaram");
    }

    #[tokio::test]
    async fn a_conversation_of_a_deleted_queue_goes_on_in_the_default_queue() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::QueueDraft;
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        let draft = |name: &str| QueueDraft {
            name: name.into(),
            agent_ids: vec!["planner".into(), "developer".into()],
            flow: Default::default(),
        };
        let id_of = |queues: Vec<OrchestrationQueue>, name: &str| queues.into_iter().find(|q| q.name == name).unwrap().id;
        let deleted = id_of(service.agents.create_queue(draft("Só código")).unwrap(), "Só código");
        let kept = id_of(service.agents.create_queue(draft("Fica")).unwrap(), "Fica");
        let start = |queue_id: &str| {
            let mut command = queue_command(None, "crie a função");
            command.queue_id = Some(queue_id.into());
            service.send(command).unwrap().conversation_id
        };
        let (orphan, other) = (start(&deleted), start(&kept));
        settled_run(&service, &orphan).await;
        settled_run(&service, &other).await;
        service.discard_plan(&orphan).unwrap();

        assert!(service.delete_queue(&deleted).unwrap().iter().all(|q| q.id != deleted));
        let queue_of = |id: &str| service.repository.get(id).unwrap().unwrap().queue_id;
        assert_eq!(queue_of(&orphan).as_deref(), Some(DEFAULT_QUEUE_ID));
        assert_eq!(queue_of(&other).as_deref(), Some(kept.as_str()), "a conversa de outra fila não muda");
        assert_eq!(service.adopt_conversations_of_missing_queues().unwrap(), 0);

        // A conversa segue recebendo pedidos, agora pela fila Padrão.
        service.send(queue_command(Some(orphan.clone()), "agora ajuste o nome")).unwrap();
        let conversation = settled_run(&service, &orphan).await;
        assert_eq!(conversation.run.map(|run| run.status), Some(RunStatus::AwaitingPlanApproval));
    }

    #[tokio::test]
    async fn a_failing_judge_stops_the_panel_and_no_reply_stays_streaming() {
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        configure_queue(&service, "aprova", &["falha", "espera"]);
        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();

        // "espera" só termina cancelado: é a falha do outro juiz que para a rodada.
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::Failed);
        assert_eq!(streaming_messages(&conversation), 0);
        let judges: Vec<MessageStatus> = conversation.messages.iter().filter(|m| m.step == Some(crate::domain::orchestration::StepKind::JudgeReview)).map(|m| m.status).collect();
        assert_eq!(judges, [MessageStatus::Error, MessageStatus::Cancelled]);

        // Continuar com o LLM trocado: o Revisor atua de novo, sem voltar ao início da fila.
        configure_queue(&service, "aprova", &["aprova"]);
        let resumed = service.resume(&receipt.conversation_id).unwrap();
        assert_eq!(resumed.current_agent_id(), Some("reviewer"));
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::Approved);
        assert!(matches!(service.resume(&receipt.conversation_id), Err(AppError::RuleViolated(_))), "só a execução que falhou continua");

        // Mensagem para um agente escolhido depois de outra falha: a execução retoma nele, com a mensagem no contexto.
        configure_queue(&service, "falha", &["aprova"]);
        service.send(queue_command(Some(receipt.conversation_id.clone()), "refaça")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        assert_eq!(settled_run(&service, &receipt.conversation_id).await.run.unwrap().status, RunStatus::Failed);
        configure_queue(&service, "aprova", &["aprova"]);
        let mut to_developer = queue_command(Some(receipt.conversation_id.clone()), "corrija o nome da função");
        to_developer.resume_agent_id = Some("developer".into());
        service.send(to_developer).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::Approved);
        let after_request = conversation.messages.iter().rposition(|m| m.content == "corrija o nome da função").unwrap();
        assert_eq!(conversation.messages[after_request + 1].agent_id.as_deref(), Some("developer"), "retoma no Desenvolvedor, sem o Planejador");

        // Sem falha, com volta: só o Desenvolvedor atua e a execução volta a aprovada, sem o Testador e o Revisor de novo.
        let approved = conversation.run.clone().unwrap();
        let mut detour = queue_command(Some(receipt.conversation_id.clone()), "renomeie a variável");
        detour.resume_agent_id = Some("developer".into());
        detour.after_recipient = AfterRecipient::ReturnToPrevious;
        service.send(detour).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.as_ref().unwrap();
        assert_eq!((run.id.as_str(), run.status, run.next_index, run.return_point), (approved.id.as_str(), RunStatus::Approved, approved.next_index, None));
        let after_detour = conversation.messages.iter().rposition(|m| m.content == "renomeie a variável").unwrap();
        let acted: Vec<Option<&str>> = conversation.messages[after_detour + 1..].iter().map(|m| m.agent_id.as_deref()).collect();
        assert_eq!(acted, [Some("developer")], "só ele atua");

        // Seguindo a fila: o Revisor de novo, e a execução termina aprovada.
        let mut follow = queue_command(Some(receipt.conversation_id.clone()), "revise de novo");
        follow.resume_agent_id = Some("reviewer".into());
        service.send(follow).unwrap();
        assert_eq!(settled_run(&service, &receipt.conversation_id).await.run.unwrap().status, RunStatus::Approved);
    }

    /// GitLab conectado que só mostra o MR da branch depois de `opened`.
    #[derive(Default)]
    struct GitlabWithoutMergeRequest {
        opened: std::sync::atomic::AtomicBool,
    }

    impl crate::application::tool_hub::IntegrationCredentials for GitlabWithoutMergeRequest {
        fn access(&self, _: crate::domain::setup::IntegrationKind) -> Result<Option<crate::application::ports::IntegrationAccess>, String> {
            Ok(Some(crate::application::ports::IntegrationAccess { base_url: "https://gitlab".into(), token: "t".into() }))
        }
    }

    #[async_trait::async_trait]
    impl crate::application::ports::MergeRequestTracker for GitlabWithoutMergeRequest {
        fn kind(&self) -> crate::domain::setup::IntegrationKind {
            crate::domain::setup::IntegrationKind::Gitlab
        }

        async fn merge_requests(
            &self,
            _: &crate::application::ports::IntegrationAccess,
            project: &str,
            branch: &str,
        ) -> Result<Vec<crate::domain::merge_request::MergeRequestOverview>, String> {
            if !self.opened.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(Vec::new());
            }
            Ok(vec![crate::domain::merge_request::MergeRequestOverview {
                project: project.into(),
                code_host: crate::domain::setup::IntegrationKind::Gitlab,
                iid: 1,
                title: "Entrega".into(),
                url: String::new(),
                state: "opened".into(),
                draft: true,
                source_branch: branch.into(),
                target_branch: "develop".into(),
                threads: Default::default(),
                pipelines: Vec::new(),
                snapshot: None,
                can_start_pipeline: false,
                pipeline_signal: None,
                behind_target_commits: None,
            }])
        }

        async fn run_job(&self, _: &crate::application::ports::IntegrationAccess, _: &str, _: u64, _: crate::domain::merge_request::JobAction) -> Result<(), String> {
            Ok(())
        }

        async fn start_pipeline(&self, _: &crate::application::ports::IntegrationAccess, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }

        async fn set_draft(
            &self,
            _: &crate::application::ports::IntegrationAccess,
            _: &str,
            _: u64,
            _: &str,
            _: bool,
        ) -> Result<(), String> {
            Ok(())
        }

        async fn close(&self, _: &crate::application::ports::IntegrationAccess, _: &str, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_plan_chooses_the_repository_and_the_agents_work_in_its_copy() {
        use crate::application::repository_service::tests::{FakeWorkspace, Settings};
        use crate::application::repository_service::RepositoryService;
        use crate::domain::orchestration::RunStatus;
        use crate::domain::repository::{BranchChoice, WorkCopyState};

        let root = std::env::temp_dir().join(format!("orquestra-fila-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let workspace = Arc::new(FakeWorkspace::default());
        let repositories = Arc::new(RepositoryService::new(Arc::new(Settings::default()), workspace.clone()));
        repositories.set_roots(&[root.display().to_string()]).await.unwrap();
        let gitlab = Arc::new(GitlabWithoutMergeRequest::default());
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let merge_requests = Arc::new(MergeRequestService::new(conversations, gitlab.clone(), vec![gitlab.clone()]));
        let service = queue_service().with_repositories(repositories).with_merge_requests(merge_requests);
        service.agents.set_models("planner", vec![judge("planeja")]).unwrap();
        for id in ["developer", "tester", "reviewer", "publisher"] {
            service.agents.set_models(id, vec![judge("confere")]).unwrap();
        }

        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.unwrap();
        assert_eq!(run.status, RunStatus::AwaitingPlanApproval);
        let planned = &run.repositories[0];
        assert_eq!((planned.project.as_str(), planned.branch.as_str(), planned.copy_state), ("cloud/caixa", "feature/CLOUD-1", WorkCopyState::Pending));
        assert_eq!(planned.local_path.as_deref().map(std::path::Path::new), Some(root.join("caixa").as_path()));

        // O usuário troca a branch no cartão; um nome inválido é recusado e o plano continua esperando.
        let choice = |branch: &str| vec![BranchChoice { project: "cloud/caixa".into(), branch: branch.into(), base_branch: Some("develop".into()) }];
        let refused = service.approve_plan(&receipt.conversation_id, &choice("com espaço")).await;
        assert!(matches!(refused, Err(AppError::RuleViolated(ref m)) if m.contains("com espaço")), "{refused:?}");
        service.approve_plan(&receipt.conversation_id, &choice("feature/CLOUD-2")).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.unwrap();
        assert_eq!(run.status, RunStatus::Approved, "{:?}", conversation.messages.last().map(|m| &m.content));
        assert!(!run.agent_ids.iter().any(|id| id == "publisher"), "o Publicador só atua na publicação");
        let copy = run.repositories[0].clone();
        assert_eq!((copy.branch.as_str(), copy.base_branch.as_deref(), copy.copy_state), ("feature/CLOUD-2", Some("develop"), WorkCopyState::KeptWithChanges));
        assert_eq!(workspace.opened.lock().unwrap().len(), 1);

        // Continuação: o Planejador vê o repositório atual; na mesma branch, a cópia mantida é reaproveitada.
        service.send(queue_command(Some(receipt.conversation_id.clone()), "ajuste o nome")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &choice("feature/CLOUD-2")).await.unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.unwrap();
        assert_eq!((run.status, run.repositories[0].work_copy.clone()), (RunStatus::Approved, copy.work_copy.clone()));
        assert_eq!(workspace.opened.lock().unwrap().len(), 1, "a cópia não foi aberta de novo");

        // O Publicador termina a publicação, mas o MR não aparece no GitLab (a CLI negou): ela falha e pode ser refeita.
        let delivery = service.deliver(&receipt.conversation_id).unwrap();
        assert_eq!(delivery.agent_ids.last().map(String::as_str), Some("publisher"));
        assert_eq!(delivery.current_agent_id(), Some("publisher"), "a fila inteira segue, com a vez no Publicador");
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::Failed);
        let note = conversation.messages.last().unwrap();
        assert!(note.content.contains("GitLab · cloud/caixa: nenhum MR aberto ou integrado para a branch feature/CLOUD-2"), "{}", note.content);
        gitlab.opened.store(true, std::sync::atomic::Ordering::SeqCst);

        // Publicar de novo: o Publicador faz commit, push e MR na mesma cópia; publicada, não publica de novo.
        let delivery = service.deliver(&receipt.conversation_id).unwrap();
        assert_eq!(delivery.agent_ids, ["planner", "developer", "tester", "reviewer", "publisher"]);
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.clone().unwrap();
        assert_eq!(run.status, RunStatus::Delivered, "{:?}", conversation.messages.last().map(|m| &m.content));
        assert_eq!(steps(&conversation).last().map(|(step, _)| *step), Some("delivery"));
        assert_eq!(run.repositories[0].work_copy, copy.work_copy, "publica na mesma cópia");
        assert!(matches!(service.deliver(&receipt.conversation_id), Err(AppError::RuleViolated(_))));

        // Depois da publicação, para o Desenvolvedor com volta: ele implementa na cópia reaberta e a execução volta a
        // publicada, sem o Publicador atuar de novo. O Publicador não recebe mensagens (refazer duplicaria o MR).
        let to = |agent_id: &str, after: AfterRecipient| {
            let mut command = queue_command(Some(receipt.conversation_id.clone()), "ajuste depois do MR");
            command.resume_agent_id = Some(agent_id.into());
            command.after_recipient = after;
            command
        };
        assert!(matches!(service.send(to("publisher", AfterRecipient::FollowQueue)), Err(AppError::RuleViolated(_))), "seguindo a fila, publicaria de novo");
        service.send(to("developer", AfterRecipient::ReturnToPrevious)).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let detoured = conversation.run.clone().unwrap();
        assert_eq!((detoured.id.as_str(), detoured.status, detoured.next_index), (run.id.as_str(), RunStatus::Delivered, run.next_index));
        assert_eq!(steps(&conversation).last().map(|(step, _)| *step), Some("implementation"));
        assert_eq!(detoured.repositories[0].copy_state, WorkCopyState::KeptWithChanges, "trabalhou na cópia reaberta");

        // Seguindo a fila do Testador: ele e o Revisor atuam, e o Publicador fica de fora (a publicação está confirmada).
        service.send(to("tester", AfterRecipient::FollowQueue)).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::Delivered);
        assert_ne!(steps(&conversation).last().map(|(step, _)| *step), Some("delivery"), "o Publicador não publica de novo");

        // Com volta, o Publicador atende a um pedido depois da publicação (ex.: as threads do MR) e a execução volta a publicada.
        service.send(to("publisher", AfterRecipient::ReturnToPrevious)).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let followed_up = conversation.run.clone().unwrap();
        assert_eq!((followed_up.status, followed_up.next_index, followed_up.is_published), (RunStatus::Delivered, run.next_index, true));
        assert_eq!(conversation.messages.last().and_then(|m| m.agent_id.as_deref()), Some("publisher"));

        // A retomada pelo Planejador conserva a branch escolhida mesmo se o plano sugerir outra.
        service.send(to("planner", AfterRecipient::FollowQueue)).unwrap();
        let revision = settled_run(&service, &receipt.conversation_id).await.run.unwrap();
        assert_ne!(revision.id, run.id);
        assert_eq!(revision.status, RunStatus::AwaitingPlanApproval);
        assert!(!revision.is_published && !revision.read_only);
        assert_eq!(revision.repositories[0].branch, "feature/CLOUD-2");
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        let revised = settled_run(&service, &receipt.conversation_id).await.run.unwrap();
        assert!(revised.can_deliver());
        assert_eq!(revised.repositories[0].branch, "feature/CLOUD-2");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn the_queue_approves_the_plan_by_itself_as_its_plan_approval_says() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::{PlanApproval, QueueFlow};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        let set_plan_approval = |plan_approval| {
            service.agents.set_queue_flow("default", QueueFlow { plan_approval, ..QueueFlow::default() }).unwrap();
        };
        let run_status = |conversation: &Conversation| conversation.run.as_ref().unwrap().status;

        // Só com dúvidas: sem a linha do plano, conta como dúvida e a fila espera.
        set_plan_approval(PlanApproval::WhenInDoubt);
        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(run_status(&conversation), RunStatus::AwaitingPlanApproval);

        // O Planejador diz que o plano está pronto: a fila segue sozinha até o fim.
        service.agents.set_models("planner", vec![judge("pronto")]).unwrap();
        service.send(queue_command(Some(receipt.conversation_id.clone()), "refaça sem perguntas")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(run_status(&conversation), RunStatus::Approved, "{:?}", steps(&conversation));
        assert!(steps(&conversation).contains(&("implementation", "-")));

        // Nunca: segue mesmo sem a linha; sempre: espera mesmo com o plano pronto.
        service.agents.set_models("planner", vec![judge("aprova")]).unwrap();
        set_plan_approval(PlanApproval::Never);
        service.send(queue_command(Some(receipt.conversation_id.clone()), "outro pedido")).unwrap();
        assert_eq!(run_status(&settled_run(&service, &receipt.conversation_id).await), RunStatus::Approved);
        service.agents.set_models("planner", vec![judge("pronto")]).unwrap();
        set_plan_approval(PlanApproval::Always);
        service.send(queue_command(Some(receipt.conversation_id.clone()), "mais um")).unwrap();
        assert_eq!(run_status(&settled_run(&service, &receipt.conversation_id).await), RunStatus::AwaitingPlanApproval);
    }

    #[tokio::test]
    async fn the_queue_stops_for_a_result_as_the_step_policy_says_and_keeps_the_rule_it_started_with() {
        use crate::domain::orchestration::RunStatus;
        use crate::domain::queue::{PlanApproval, QueueFlow, ResultApproval};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        let set_policies = |policies: &[(&str, ResultApproval)]| {
            let step_policies = policies.iter().map(|(id, approval)| (id.to_string(), *approval)).collect();
            let flow = QueueFlow { plan_approval: PlanApproval::Never, step_policies, ..QueueFlow::default() };
            service.agents.set_queue_flow("default", flow).unwrap();
        };
        let run_of = |conversation: &Conversation| conversation.run.clone().unwrap();

        // Sempre: a fila para no resultado do Desenvolvedor, com a vez nele.
        set_policies(&[("developer", ResultApproval::Always)]);
        let conversation_id = service.send(queue_command(None, "crie a função")).unwrap().conversation_id;
        let conversation = settled_run(&service, &conversation_id).await;
        let run = run_of(&conversation);
        let awaiting = run.awaiting_step.clone().expect("o resultado espera a aprovação");
        assert_eq!((run.status, run.current_agent_id(), awaiting.agent_id.as_str()), (RunStatus::AwaitingStepApproval, Some("developer"), "developer"));
        assert_eq!(steps(&conversation), [("plan", "-"), ("implementation", "-")]);
        assert_eq!(conversation.messages.last().map(|m| m.id.as_str()), Some(awaiting.message_id.as_str()));

        // Editar a fila agora não muda esta execução: o ajuste refaz o Desenvolvedor e ele espera de novo.
        set_policies(&[]);
        service.send(queue_command(Some(conversation_id.clone()), "use outro nome")).unwrap();
        let conversation = settled_run(&service, &conversation_id).await;
        let run = run_of(&conversation);
        assert_eq!(run.status, RunStatus::AwaitingStepApproval, "{:?}", steps(&conversation));
        assert_eq!(steps(&conversation), [("plan", "-"), ("implementation", "-"), ("implementation", "-")]);

        // Aprovar o resultado antigo é recusado; o atual segue a fila até o fim.
        let stale = service.approve_step(&conversation_id, &awaiting.message_id);
        assert!(matches!(stale, Err(AppError::RuleViolated(_))));
        service.approve_step(&conversation_id, &run.awaiting_step.unwrap().message_id).unwrap();
        let conversation = settled_run(&service, &conversation_id).await;
        assert_eq!(run_of(&conversation).status, RunStatus::Approved, "{:?}", steps(&conversation));
        assert!(steps(&conversation).ends_with(&[("test", "approved"), ("judgeReview", "approved"), ("verdict", "approved"), ("delivery", "-")]));

        // Só com dúvidas: o Testador sem a linha do resultado espera; pronto, segue. A pergunta da etapa chega a ele.
        set_policies(&[("tester", ResultApproval::WhenInDoubt)]);
        service.send(queue_command(Some(conversation_id.clone()), "outro pedido")).unwrap();
        let run = run_of(&settled_run(&service, &conversation_id).await);
        assert_eq!((run.status, run.current_agent_id()), (RunStatus::AwaitingStepApproval, Some("tester")));
        service.discard_step(&conversation_id).await.unwrap();
        assert_eq!(run_of(&settled_run(&service, &conversation_id).await).status, RunStatus::Cancelled);
        service.agents.set_models("tester", vec![judge("pronto")]).unwrap();
        service.send(queue_command(Some(conversation_id.clone()), "mais um")).unwrap();
        assert_eq!(run_of(&settled_run(&service, &conversation_id).await).status, RunStatus::Approved);

        // O Revisor, último da fila, em "sempre": o veredito aprovado espera e aprovar termina a execução.
        set_policies(&[("reviewer", ResultApproval::Always)]);
        service.send(queue_command(Some(conversation_id.clone()), "revise de novo")).unwrap();
        let run = run_of(&settled_run(&service, &conversation_id).await);
        assert_eq!((run.status, run.current_agent_id()), (RunStatus::AwaitingStepApproval, Some("reviewer")));
        service.approve_step(&conversation_id, &run.awaiting_step.unwrap().message_id).unwrap();
        assert_eq!(run_of(&settled_run(&service, &conversation_id).await).status, RunStatus::Approved);

        // A reprovação não é um resultado a aprovar: segue "Quando der errado", mesmo com o Revisor em "sempre".
        configure_queue(&service, "aprova", &["reprova"]);
        service.send(queue_command(Some(conversation_id.clone()), "revise")).unwrap();
        let conversation = settled_run(&service, &conversation_id).await;
        assert_eq!(run_of(&conversation).status, RunStatus::AwaitingRecovery, "{:?}", steps(&conversation));

        // Encerrar ou aprovar sem nada esperando é recusado.
        assert!(matches!(service.discard_step(&conversation_id).await, Err(AppError::RuleViolated(_))));
    }

    #[tokio::test]
    async fn explicit_continuation_runs_the_remaining_queue_after_a_local_plan() {
        use crate::domain::orchestration::{RequestReach, RunStatus};
        use crate::domain::routing::{RouteChoice, RouteDecision, RouteKind};

        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        for content in ["@Desenvolvedor siga a fila depois", "então vá para o desenvolvimento", "siga a fila"] {
            let mut plan = queue_command(None, "planeje um aplicativo local");
            plan.scope = Some(RequestScope { agent_id: "planner".into(), reach: RequestReach::OnlyAgent, follow_to_end: false });
            let id = service.send(plan).unwrap().conversation_id;
            let waiting = settled_run(&service, &id).await;
            assert_eq!(waiting.run.unwrap().status, RunStatus::AwaitingPlanApproval);
            service.approve_plan(&id, &[]).await.unwrap();
            let planned = settled_run(&service, &id).await;
            assert_eq!(planned.run.unwrap().status, RunStatus::Completed);

            let decision = service.route_request(RouteCommand {
                request_id: id.clone(),
                conversation_id: Some(id.clone()),
                queue_id: None,
                content: content.into(),
                resume: vec![],
                mention_default: content.starts_with('@').then(|| RouteChoice::normalized(
                    RouteKind::OnlyAgent, Some("developer".into()), None, false,
                )),
                model: None,
                effort: None,
            }).await.unwrap();
            let RouteDecision::Route { choice, .. } = decision else { panic!("esperava uma escolha") };
            assert_eq!(choice.kind, RouteKind::FromAgent);
            assert_eq!(choice.agent_id.as_deref(), Some("developer"));
            let mut next = queue_command(Some(id.clone()), content);
            next.direct_mention = content.starts_with('@');
            next.scope = Some(RequestScope { agent_id: choice.agent_id.unwrap(), reach: RequestReach::FromAgent, follow_to_end: false });
            service.send(next).unwrap();
            let done = settled_run(&service, &id).await;
            let run = done.run.as_ref().unwrap();
            assert_eq!(run.agent_ids, ["developer", "tester", "reviewer"]);
            assert_eq!(run.status, RunStatus::Approved);
            assert_eq!(steps(&done)[..3], [("plan", "-"), ("implementation", "-"), ("test", "approved")]);
        }
    }

    #[tokio::test]
    async fn a_direct_continuation_reaches_the_publisher_from_every_stage() {
        use crate::domain::orchestration::RequestReach;
        use crate::domain::queue::{PlanApproval, QueueFlow};
        use crate::domain::routing::{RouteChoice, RouteDecision, RouteKind};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        service.agents.set_models("publisher", vec![judge("aprova")]).unwrap();
        service.agents.set_queue_flow("default", QueueFlow { plan_approval: PlanApproval::Never, ..QueueFlow::default() }).unwrap();
        let queue = ["planner", "developer", "tester", "reviewer", "publisher"];
        for (index, agent) in queue.iter().enumerate() {
            let name = service.agents.find(agent).unwrap().name;
            let content = format!("@{name} faça sua parte e depois siga a fila");
            let decision = service.route_request(RouteCommand {
                request_id: agent.to_string(), conversation_id: None, queue_id: Some("default".into()), content: content.clone(),
                resume: vec![], mention_default: Some(RouteChoice::normalized(RouteKind::OnlyAgent, Some(agent.to_string()), None, false)),
                model: None, effort: None,
            }).await.unwrap();
            let RouteDecision::Route { choice, .. } = decision else { panic!("esperava continuação") };
            assert_eq!(choice.kind, RouteKind::FromAgent);
            let mut command = queue_command(None, &content);
            command.direct_mention = true;
            command.scope = Some(RequestScope { agent_id: choice.agent_id.unwrap(), reach: RequestReach::FromAgent, follow_to_end: false });
            let id = service.send(command).unwrap().conversation_id;
            let conversation = settled_run(&service, &id).await;
            let mut actors: Vec<_> = conversation.messages.iter().filter_map(|m| m.agent_id.as_deref()).collect();
            actors.dedup();
            assert_eq!(actors, queue[index..]);
            assert_eq!(steps(&conversation).last().unwrap().0, "delivery");
        }
    }

    #[tokio::test]
    async fn a_request_to_one_agent_runs_only_its_slice_and_never_publishes() {
        use crate::domain::orchestration::{RequestReach, RunStatus};
        use crate::domain::queue::{PlanApproval, QueueFlow};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        let flow = |plan_approval| QueueFlow { plan_approval, ..QueueFlow::default() };
        service.agents.set_queue_flow("default", flow(PlanApproval::Never)).unwrap();
        let scoped = |conversation_id: Option<String>, agent_id: &str, reach| {
            let mut command = queue_command(conversation_id, "rode os testes");
            command.scope = Some(RequestScope { agent_id: agent_id.into(), reach, follow_to_end: false });
            command
        };

        // Só o Testador, mesmo numa conversa nova sem repositório.
        let conversation_id = service.send(scoped(None, "tester", RequestReach::OnlyAgent)).unwrap().conversation_id;
        let conversation = settled_run(&service, &conversation_id).await;
        let run = conversation.run.clone().unwrap();
        assert_eq!(run.agent_ids, ["tester"]);
        assert_eq!(steps(&conversation), [("test", "approved")]);
        assert_eq!((run.status, run.publishes), (RunStatus::Approved, false), "sem o Desenvolvedor, não há o que publicar");

        // Até o Desenvolvedor: a fila para nele, sem verificação, e só publica pelo botão.
        service.send(scoped(Some(conversation_id.clone()), "developer", RequestReach::UpToAgent)).unwrap();
        let conversation = settled_run(&service, &conversation_id).await;
        let run = conversation.run.clone().unwrap();
        assert_eq!(run.agent_ids, ["planner", "developer"]);
        assert_eq!((run.status, run.publishes, run.scope.is_some()), (RunStatus::Completed, true, true));

        // Mesmo até o Desenvolvedor, a consulta não substitui a tarefa nem publica.
        let previous_id = run.id;
        let mut read_only = scoped(Some(conversation_id.clone()), "developer", RequestReach::UpToAgent);
        read_only.read_only = true;
        service.send(read_only).unwrap();
        let answered = settled_run(&service, &conversation_id).await;
        let run = answered.run.as_ref().unwrap();
        assert_eq!((&run.id, run.status, run.publishes), (&previous_id, RunStatus::Completed, true));
        assert!(steps(&answered).ends_with(&[("contribution", "-"), ("contribution", "-")]));

        // Com o plano esperando aprovação, a mensagem é um ajuste dele: escolher quem atende é recusado.
        service.agents.set_queue_flow("default", flow(PlanApproval::Always)).unwrap();
        service.send(queue_command(Some(conversation_id.clone()), "outro pedido")).unwrap();
        let run = settled_run(&service, &conversation_id).await.run.unwrap();
        assert_eq!(run.status, RunStatus::AwaitingPlanApproval);
        let refused = service.send(scoped(Some(conversation_id.clone()), "tester", RequestReach::OnlyAgent));
        assert!(matches!(refused, Err(AppError::RuleViolated(_))));
    }

    #[tokio::test]
    async fn read_only_questions_do_not_start_a_plan_or_replace_the_work() {
        use crate::domain::orchestration::{RequestReach, RunStatus};
        use crate::domain::queue::{PlanApproval, PublicationMode, QueueFlow, ResultApproval};
        let service = queue_service();
        configure_queue(&service, "aprova", &["aprova"]);
        service.agents.set_queue_flow("default", QueueFlow {
            plan_approval: PlanApproval::Always, publication: PublicationMode::Automatic,
            step_policies: [("developer".to_string(), ResultApproval::Always)].into_iter().collect(),
            ..QueueFlow::default()
        }).unwrap();
        let mut question = queue_command(None, "resuma a fila inteira");
        question.read_only = true;
        let id = service.send(question).unwrap().conversation_id;
        let answered = settled_run(&service, &id).await;
        assert_eq!(steps(&answered), [("contribution", "-")]);
        let run = answered.run.unwrap();
        assert_eq!((run.status, run.read_only, run.publishes), (RunStatus::Completed, true, false));

        let mut question = queue_command(Some(id.clone()), "o que foi implementado?");
        question.read_only = true;
        question.scope = Some(RequestScope { agent_id: "developer".into(), reach: RequestReach::OnlyAgent, follow_to_end: false });
        service.send(question).unwrap();
        let answered = settled_run(&service, &id).await;
        assert_eq!(answered.messages.last().unwrap().agent_id.as_deref(), Some("developer"));
        assert_eq!(steps(&answered), [("contribution", "-"), ("contribution", "-")]);
        assert_eq!(answered.run.unwrap().id, run.id);
        // Falha e nova tentativa da primeira consulta com a política de plano "Sempre".
        service.agents.set_models("planner", vec![judge("falha")]).unwrap();
        let mut retry = queue_command(None, "explique o plano");
        retry.read_only = true;
        let other = service.send(retry).unwrap().conversation_id;
        assert_eq!(settled_run(&service, &other).await.run.unwrap().status, RunStatus::Failed);
        service.agents.set_models("planner", vec![judge("aprova")]).unwrap();
        service.resume(&other).unwrap();
        let retried = settled_run(&service, &other).await;
        assert_eq!(retried.run.as_ref().unwrap().status, RunStatus::Completed);
        assert_eq!(retried.messages.last().unwrap().step, Some(crate::domain::orchestration::StepKind::Contribution));
        service.send(queue_command(Some(id.clone()), "implemente a mudança")).unwrap();
        assert_eq!(settled_run(&service, &id).await.run.unwrap().status, RunStatus::AwaitingPlanApproval);
    }

    #[tokio::test]
    async fn an_agent_put_after_the_publisher_later_still_receives_about_the_publication() {
        use crate::application::repository_service::tests::{FakeWorkspace, Settings};
        use crate::application::repository_service::RepositoryService;
        use crate::domain::agent::{AgentAppearance, AgentDraft, ModelSource};
        use crate::domain::orchestration::{RunKind, RunStatus};
        use crate::domain::queue::{PlanApproval, PublicationMode, QueueDraft, QueueFlow};

        let root = std::env::temp_dir().join(format!("orquestra-fila-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let repositories = Arc::new(RepositoryService::new(Arc::new(Settings::default()), Arc::new(FakeWorkspace::default())));
        repositories.set_roots(&[root.display().to_string()]).await.unwrap();
        let gitlab = Arc::new(GitlabWithoutMergeRequest::default());
        gitlab.opened.store(true, std::sync::atomic::Ordering::SeqCst);
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let merge_requests = Arc::new(MergeRequestService::new(conversations, gitlab.clone(), vec![gitlab]));
        let service = queue_service().with_repositories(repositories).with_merge_requests(merge_requests);
        service.agents.set_models("planner", vec![judge("planeja")]).unwrap();
        for id in ["developer", "tester", "reviewer", "publisher"] {
            service.agents.set_models(id, vec![judge("confere")]).unwrap();
        }
        let request = ["planner", "developer", "tester", "reviewer", "publisher"].map(String::from).to_vec();
        let draft = |agent_ids: Vec<String>| QueueDraft {
            name: "Com auxílio".into(),
            agent_ids,
            flow: QueueFlow { plan_approval: PlanApproval::Never, publication: PublicationMode::Automatic, ..QueueFlow::default() },
        };
        let queue_id = service.agents.create_queue(draft(request.clone())).unwrap().pop().unwrap().id;
        let mut first = queue_command(None, "crie a função");
        first.queue_id = Some(queue_id.clone());
        let conversation_id = service.send(first).unwrap().conversation_id;
        let published = settled_run(&service, &conversation_id).await.run.unwrap();
        assert_eq!((published.kind, published.status, published.is_published), (RunKind::Delivery, RunStatus::Delivered, true));

        // Depois de publicar, um agente novo entra na fila depois do Publicador.
        let helper = service
            .agents
            .create_agent(AgentDraft {
                name: "Auxiliar".into(),
                description: "Resume o que foi feito".into(),
                system_prompt: "Resuma o que foi feito.".into(),
                appearance: AgentAppearance { glyph: "book".into(), color: "#BF3989".into() },
                models: vec![judge("confere")],
                model_source: ModelSource::Specific,
                phase: crate::domain::agent::AgentPhase::Free,
            })
            .unwrap();
        service.agents.update_queue(&queue_id, draft([request.clone(), vec![helper.id.clone()]].concat())).unwrap();
        let to_helper = |conversation_id: &str| {
            let mut command = queue_command(Some(conversation_id.into()), "resuma para a daily");
            command.queue_id = Some(queue_id.clone());
            command.resume_agent_id = Some(helper.id.clone());
            command.after_recipient = AfterRecipient::ReturnToPrevious;
            command
        };
        service.send(to_helper(&conversation_id)).unwrap();
        let run = settled_run(&service, &conversation_id).await.run.unwrap();
        assert_eq!((run.id.as_str(), run.status), (published.id.as_str(), RunStatus::Delivered));
        assert_eq!(run.agent_ids.last(), Some(&helper.id));

        // Também com um pedido novo interrompido no meio.
        service.agents.set_models("planner", vec![judge("falha")]).unwrap();
        let mut failing = queue_command(Some(conversation_id.clone()), "outro pedido");
        failing.queue_id = Some(queue_id.clone());
        service.send(failing).unwrap();
        assert_eq!(settled_run(&service, &conversation_id).await.run.map(|r| r.status), Some(RunStatus::Failed));
        service.send(to_helper(&conversation_id)).unwrap();
        let run = settled_run(&service, &conversation_id).await.run.unwrap();
        assert_eq!((run.kind, run.status, run.agent_ids.last()), (RunKind::Delivery, RunStatus::Delivered, Some(&helper.id)));
    }

    #[tokio::test]
    async fn a_queue_that_publishes_by_itself_starts_the_publication_when_the_work_is_approved() {
        use crate::domain::orchestration::RequestReach;
        use crate::application::repository_service::tests::{FakeWorkspace, Settings};
        use crate::application::repository_service::RepositoryService;
        use crate::domain::orchestration::{RunKind, RunStatus};
        use crate::domain::queue::{PlanApproval, PublicationMode, QueueDraft, QueueFlow};

        let root = std::env::temp_dir().join(format!("orquestra-fila-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let repositories = Arc::new(RepositoryService::new(Arc::new(Settings::default()), Arc::new(FakeWorkspace::default())));
        repositories.set_roots(&[root.display().to_string()]).await.unwrap();
        let gitlab = Arc::new(GitlabWithoutMergeRequest::default());
        gitlab.opened.store(true, std::sync::atomic::Ordering::SeqCst);
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let merge_requests = Arc::new(MergeRequestService::new(conversations, gitlab.clone(), vec![gitlab]));
        let service = queue_service().with_repositories(repositories).with_merge_requests(merge_requests);
        service.agents.set_models("planner", vec![judge("planeja")]).unwrap();
        for id in ["developer", "tester", "reviewer", "publisher"] {
            service.agents.set_models(id, vec![judge("confere")]).unwrap();
        }
        let flow = |publication| QueueFlow { plan_approval: PlanApproval::Never, publication, ..QueueFlow::default() };

        // Ao clicar em Publicar: a fila para aprovada, com o botão.
        service.agents.set_queue_flow("default", flow(PublicationMode::OnClick)).unwrap();
        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        let run = settled_run(&service, &receipt.conversation_id).await.run.unwrap();
        assert_eq!((run.kind, run.status), (RunKind::Task, RunStatus::Approved));

        // A continuação começa no Testador, reutiliza o projeto e obedece à parada do Publicador.
        for mode in [PublicationMode::OnClick, PublicationMode::Automatic, PublicationMode::ApproveEachStep] {
            service.agents.set_queue_flow("default", flow(PublicationMode::OnClick)).unwrap();
            let id = service.send(queue_command(None, "prepare o projeto")).unwrap().conversation_id;
            let before = settled_run(&service, &id).await;
            assert!(before.run.as_ref().unwrap().can_deliver());
            service.agents.set_queue_flow("default", flow(mode)).unwrap();
            let mut next = queue_command(Some(id.clone()), "@Testador rode os testes e depois siga a fila");
            next.direct_mention = true;
            next.scope = Some(RequestScope {
                agent_id: "tester".into(), reach: crate::domain::orchestration::RequestReach::FromAgent, follow_to_end: false,
            });
            service.send(next).unwrap();
            let after = settled_run(&service, &id).await;
            let run = after.run.as_ref().unwrap();
            let calls = steps(&after);
            let added = &calls[steps(&before).len()..];
            assert_eq!(added.first().unwrap().0, "test");
            assert!(added.iter().any(|(step, _)| *step == "verdict"));
            assert_eq!(run.flow.publication, mode);
            if mode == PublicationMode::OnClick {
                assert!(run.can_deliver());
                assert_eq!(added.last().unwrap().0, "verdict");
                service.deliver(&id).unwrap();
                assert_eq!(settled_run(&service, &id).await.run.unwrap().status, RunStatus::Delivered);
            } else {
                assert_eq!((run.kind, run.status), (RunKind::Delivery, RunStatus::Delivered));
                assert_eq!(added.last().unwrap().0, "delivery");
            }
        }
        service.agents.set_queue_flow("default", flow(PublicationMode::OnClick)).unwrap();

        // Dois ciclos na mesma branch, com as paradas atuais e sem republicar durante consultas.
        let id = service.send(queue_command(None, "prepare a alteração")).unwrap().conversation_id;
        settled_run(&service, &id).await;
        service.deliver(&id).unwrap();
        let published = settled_run(&service, &id).await.run.unwrap();
        let mut question = queue_command(Some(id.clone()), "O que foi implementado?");
        question.read_only = true;
        question.scope = Some(RequestScope { agent_id: "developer".into(), reach: RequestReach::OnlyAgent, follow_to_end: false });
        service.send(question).unwrap();
        let answered = settled_run(&service, &id).await;
        assert_eq!(answered.run.unwrap().id, published.id);
        assert_eq!(answered.messages.last().unwrap().agent_id.as_deref(), Some("developer"));
        for mode in [PublicationMode::Automatic, PublicationMode::OnClick] {
            service.agents.set_queue_flow("default", flow(mode)).unwrap();
            let mut edit = queue_command(Some(id.clone()), "aplique a refatoração");
            edit.resume_agent_id = Some("developer".into());
            edit.after_recipient = AfterRecipient::FollowQueue;
            service.send(edit).unwrap();
            let after = settled_run(&service, &id).await.run.unwrap();
            assert_ne!(after.id, published.id);
            assert_eq!(after.repositories[0].branch, published.repositories[0].branch);
            assert_eq!(after.flow.publication, mode);
            if mode == PublicationMode::Automatic {
                assert!(after.is_published);
                assert_eq!(after.status, RunStatus::Delivered);
            } else {
                assert!(after.can_deliver());
                assert_eq!(after.status, RunStatus::Approved);
            }
        }

        // Um cartão antigo de desenvolvimento bloqueado na entrega deve funcionar após atualizar.
        use crate::domain::recovery::{PendingRecovery, RecoveryChoice, Trouble};
        service.deliver(&id).unwrap();
        let mut old = settled_run(&service, &id).await.run.unwrap();
        old.next_index = 1;
        old.wait_for_recovery(PendingRecovery {
            trouble: Trouble::Blocked,
            agent_id: "developer".into(),
            message_id: "blocker".into(),
            suggestion: None,
            reason: "somente leitura".into(),
            candidate_ids: vec!["planner".into()],
            fallback_agent_id: Some("planner".into()),
        });
        service.repository.update(&id, &mut |conversation| conversation.run = Some(old.clone())).unwrap();
        service.agents.set_models("planner", vec![judge("resolve")]).unwrap();
        let resumed = service.resolve_recovery(&id, RecoveryChoice::SendTo { agent_id: "planner".into() }).await.unwrap();
        assert_eq!(resumed.kind, RunKind::Task);
        assert!(!resumed.is_published && !resumed.read_only);
        assert_eq!(resumed.repositories[0].branch, old.repositories[0].branch);
        let recovered = settled_run(&service, &id).await.run.unwrap();
        assert_eq!(recovered.status, RunStatus::Approved);
        service.agents.set_models("planner", vec![judge("planeja")]).unwrap();

        // Parada esperando o Publicar, a mensagem ao Publicador (seguindo a fila) é a publicação, com o pedido dela; com
        // volta, não (publicar não volta). Numa conversa à parte, para a de cima seguir como estava.
        let waiting = service.send(queue_command(None, "crie outra função")).unwrap().conversation_id;
        assert_eq!(settled_run(&service, &waiting).await.run.map(|r| r.status), Some(RunStatus::Approved));
        let to_publisher = |after: AfterRecipient| {
            let mut command = queue_command(Some(waiting.clone()), "use o título 'Validação de CPF' no MR");
            command.resume_agent_id = Some("publisher".into());
            command.after_recipient = after;
            command
        };
        assert!(matches!(service.send(to_publisher(AfterRecipient::ReturnToPrevious)), Err(AppError::RuleViolated(_))));
        service.send(to_publisher(AfterRecipient::FollowQueue)).unwrap();
        let conversation = settled_run(&service, &waiting).await;
        let published = conversation.run.clone().unwrap();
        assert_eq!((published.kind, published.status), (RunKind::Delivery, RunStatus::Delivered), "{:?}", steps(&conversation));
        assert_eq!(steps(&conversation).last().map(|(step, _)| *step), Some("delivery"));
        let request = conversation.messages.iter().rev().find(|m| m.role == crate::domain::conversation::Role::User).unwrap();
        assert!(request.content.contains("Validação de CPF"), "o pedido fica na conversa, para o Publicador");

        // Automática: do pedido ao MR sem parar.
        service.agents.set_queue_flow("default", flow(PublicationMode::Automatic)).unwrap();
        service.send(queue_command(Some(receipt.conversation_id.clone()), "ajuste o nome")).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.clone().unwrap();
        let last = conversation.messages.last().map(|m| &m.content);
        assert_eq!((run.kind, run.status), (RunKind::Delivery, RunStatus::Delivered), "{last:?}");
        assert_eq!(steps(&conversation).last().map(|(step, _)| *step), Some("delivery"));

        // Com volta para o Revisor, a execução só volta a publicada: não publica de novo.
        let mut detour = queue_command(Some(receipt.conversation_id.clone()), "revise de novo");
        detour.resume_agent_id = Some("reviewer".into());
        detour.after_recipient = AfterRecipient::ReturnToPrevious;
        service.send(detour).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().map(|r| (r.id.clone(), r.status)), Some((run.id.clone(), RunStatus::Delivered)));
        assert_ne!(steps(&conversation).last().map(|(step, _)| *step), Some("delivery"));

        // Um pedido novo que falha no plano não esconde a publicação: o Publicador ainda recebe, com volta, sobre ela.
        service.agents.set_models("planner", vec![judge("falha")]).unwrap();
        service.send(queue_command(Some(receipt.conversation_id.clone()), "outro pedido")).unwrap();
        let interrupted = settled_run(&service, &receipt.conversation_id).await.run.unwrap();
        assert_eq!((interrupted.kind, interrupted.status), (RunKind::Task, RunStatus::Failed));
        assert_eq!(interrupted.previous_publication.as_ref().map(|p| p.run_id.as_str()), Some(run.id.as_str()));
        let to_publisher = |after| {
            let mut command = queue_command(Some(receipt.conversation_id.clone()), "responda as threads do MR");
            command.resume_agent_id = Some("publisher".into());
            command.after_recipient = after;
            command
        };
        assert!(service.send(to_publisher(AfterRecipient::FollowQueue)).is_err(), "seguindo a fila, a publicação seria refeita");
        service.send(to_publisher(AfterRecipient::ReturnToPrevious)).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let reopened = conversation.run.clone().unwrap();
        assert_ne!(reopened.id, run.id, "a publicação volta como a execução mais recente");
        assert_eq!((reopened.kind, reopened.status, reopened.is_published), (RunKind::Delivery, RunStatus::Delivered, true));
        assert_eq!(steps(&conversation).last().map(|(step, _)| *step), Some("delivery"));
        service.agents.set_models("planner", vec![judge("planeja")]).unwrap();

        // Sem o Publicador na fila não há publicação, nem com "Automática": a fila termina no último agente.
        let queues = service
            .agents
            .create_queue(QueueDraft {
                name: "Sem publicar".into(),
                agent_ids: ["planner", "developer", "tester", "reviewer"].map(String::from).to_vec(),
                flow: flow(PublicationMode::Automatic),
            })
            .unwrap();
        let mut without_publisher = queue_command(None, "crie a função");
        without_publisher.queue_id = queues.iter().find(|q| q.name == "Sem publicar").map(|q| q.id.clone());
        let receipt = service.send(without_publisher).unwrap();
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        let run = conversation.run.clone().unwrap();
        assert_eq!((run.kind, run.status, run.publishes), (RunKind::Task, RunStatus::Approved, false));
        assert!(!conversation.messages.iter().any(|m| m.content.contains("A publicação não começou sozinha")));
        assert!(service.deliver(&receipt.conversation_id).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn the_plan_cannot_be_decided_while_the_run_is_going_and_cancel_reaches_every_judge() {
        use crate::domain::orchestration::RunStatus;
        let service = queue_service();
        configure_queue(&service, "aprova", &["espera", "aprova"]);
        let receipt = service.send(queue_command(None, "crie a função")).unwrap();
        settled_run(&service, &receipt.conversation_id).await;
        service.approve_plan(&receipt.conversation_id, &[]).await.unwrap();
        wait_for_judges(&service, &receipt.conversation_id, 2).await;

        // Com a execução andando, a conversa está reservada: aprovar, descartar ou enviar é recusado.
        assert!(service.approve_plan(&receipt.conversation_id, &[]).await.is_err());
        assert!(service.discard_plan(&receipt.conversation_id).is_err());
        assert!(service.send(queue_command(Some(receipt.conversation_id.clone()), "outro")).is_err());

        assert!(service.cancel(&receipt.conversation_id));
        let conversation = settled_run(&service, &receipt.conversation_id).await;
        assert_eq!(conversation.run.as_ref().unwrap().status, RunStatus::Cancelled);
        assert_eq!(streaming_messages(&conversation), 0);
        assert!(!steps(&conversation).iter().any(|(s, _)| *s == "verdict"), "cancelado, o painel não decide");
    }
}

