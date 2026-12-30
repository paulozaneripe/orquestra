//! Adaptador de entrada: JSON-RPC 2.0 sobre stdin/stdout, uma mensagem por linha (NDJSON).
//! stdout é exclusivo do protocolo; logs vão para stderr.
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::application::agent_service::AgentService;
use crate::application::agents_md_service::AgentsMdService;
use crate::application::catalog_service::CatalogService;
use crate::application::changes_service::ChangesService;
use crate::application::attachment_service::AttachmentService;
use crate::application::chat_service::{ChatService, ResumeOption, RouteCommand, RouterModelChoice, SendMessageCommand};
use crate::application::error::AppError;
use crate::application::events::CoreEvent;
use crate::application::mcp_server_service::McpServerService;
use crate::application::merge_request_service::MergeRequestService;
use crate::application::preferences_service::PreferencesService;
use crate::application::ports::EventPublisher;
use crate::application::repository_service::RepositoryService;
use crate::application::setup_service::{HostIdentityCommand, SaveGitProfileCommand, SetupService};
use crate::application::run_overview_service::RunOverviewService;
use crate::application::task_service::TaskService;
use crate::application::tool_hub::ToolHub;
use crate::application::agent_service::BuiltInSettings;
use crate::domain::agent::{AgentAppearance, AgentDraft, AgentPhase, ModelRef, ModelSource};
use crate::domain::agents_md::AgentsMdSource;
use crate::domain::changes::ChangesRange;
use crate::domain::conversation::ConversationCursor;
use crate::domain::orchestration::{AfterRecipient, RequestScope, RunActivity};
use crate::domain::recovery::{OrchestratorLlm, RecoveryChoice};
use crate::domain::routing::{RouteChoice, RouteNote};
use crate::domain::merge_request::JobAction;
use crate::domain::effort::{Effort, PermissionMode};
use crate::domain::locale::{locale, tr, LanguagePreference, Locale};
use crate::domain::mcp_server::McpServerDraft;
use crate::domain::tools::ToolAccess;
use crate::domain::queue::{QueueDraft, QueueFlow};
use crate::domain::repository::BranchChoice;
use crate::domain::setup::IntegrationKind;

pub const PROTOCOL_VERSION: &str = "0.1";

const PARSE_ERROR: i64 = -32700;
const METHOD_NOT_FOUND: i64 = -32601;

/// Fila única de saída: garante que linhas de respostas e eventos nunca se intercalem.
#[derive(Clone)]
pub struct OutboundWriter(UnboundedSender<String>);

impl OutboundWriter {
    pub fn channel() -> (Self, UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self(tx), rx)
    }

    fn send(&self, message: Value) {
        let _ = self.0.send(message.to_string());
    }
}

/// Escreve as mensagens da fila no stdout até o canal fechar.
pub async fn run_writer(mut rx: UnboundedReceiver<String>) {
    let mut stdout = tokio::io::stdout();
    while let Some(line) = rx.recv().await {
        let write = async {
            stdout.write_all(line.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await
        };
        if write.await.is_err() {
            break;
        }
    }
}

/// Publica eventos de domínio como notificações JSON-RPC.
pub struct JsonRpcEventPublisher(pub OutboundWriter);

impl EventPublisher for JsonRpcEventPublisher {
    fn publish(&self, event: CoreEvent) {
        self.0.send(json!({ "jsonrpc": "2.0", "method": event.method(), "params": event.payload() }));
    }
}

#[derive(Deserialize)]
struct Request {
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestIdParams {
    request_id: String,
}

/// Escolha automática: o pedido, onde ele está e com quem a execução parada pode continuar.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RouteParams {
    request_id: String,
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    queue_id: Option<String>,
    content: String,
    #[serde(default)]
    resume: Vec<ResumeOption>,
    #[serde(default)]
    mention_default: Option<RouteChoice>,
    #[serde(default)]
    model: Option<RouterModelChoice>,
    #[serde(default)]
    effort: Option<Effort>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MergeRequestParams {
    conversation_id: String,
    project: String,
    iid: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetDraftParams {
    conversation_id: String,
    project: String,
    iid: u64,
    draft: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunJobParams {
    conversation_id: String,
    project: String,
    iid: u64,
    job_id: u64,
    action: JobAction,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepositoryRootsParams {
    roots: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApprovePlanParams {
    conversation_id: String,
    /// Branches escolhidas no cartão do plano (sem a lista, valem as do plano).
    #[serde(default)]
    repositories: Vec<BranchChoice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConversationIdParams {
    conversation_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApproveStepParams {
    conversation_id: String,
    /// A mensagem do resultado que o usuário aprovou (outra, mais nova, é recusada).
    message_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskCommentTextParams {
    conversation_id: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskCommentEditParams {
    conversation_id: String,
    comment_id: String,
    text: String,
}

#[derive(Deserialize)]
struct QueryParams {
    query: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskCommentParams {
    conversation_id: String,
    comment_id: String,
}

/// `ranges`: intervalo do diff por projeto; sem ele (pedidos antigos), da base até a versão atual.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangesListParams {
    conversation_id: String,
    #[serde(default)]
    ranges: std::collections::HashMap<String, ChangesRange>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatSendParams {
    conversation_id: Option<String>,
    /// Fila do chat novo; ausente = chat livre.
    #[serde(default)]
    queue_id: Option<String>,
    provider_id: String,
    model: String,
    content: String,
    #[serde(default)]
    attachment_ids: Vec<String>,
    /// Ausentes = padrões (esforço médio, ignorar permissões).
    #[serde(default)]
    effort: Effort,
    #[serde(default)]
    permission_mode: PermissionMode,
    /// Agente que recebe a mensagem com a execução da fila parada (a execução retoma nele).
    #[serde(default)]
    resume_agent_id: Option<String>,
    /// Depois dele: segue a fila (padrão) ou volta a onde a execução estava.
    #[serde(default)]
    after_recipient: AfterRecipient,
    /// Pedido novo dirigido a um agente (só ele ou até ele); ausente = a fila inteira.
    #[serde(default)]
    scope: Option<RequestScope>,
    #[serde(default)]
    direct_mention: bool,
    /// Pedido novo só de consulta: os agentes não alteram arquivos nem publicam.
    #[serde(default)]
    read_only: bool,
    /// A escolha automática que levou a mensagem: fica registrada nela.
    #[serde(default)]
    routing: Option<RouteNote>,
    /// O LLM do Orquestrador das Configurações (decide quando algo dá errado); ausente = o padrão.
    #[serde(default)]
    orchestrator: Option<OrchestratorLlm>,
}

/// A decisão do usuário sobre o problema que espera ("Quando der errado").
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolveRecoveryParams {
    conversation_id: String,
    choice: RecoveryChoice,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OlderMessagesParams {
    conversation_id: String,
    before_message_id: String,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddAttachmentParams {
    name: String,
    data_base64: String,
}

/// Campos editáveis de um agente personalizado.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentDraftParams {
    name: String,
    #[serde(default)]
    description: String,
    system_prompt: String,
    appearance: AgentAppearance,
    #[serde(default)]
    models: Vec<ModelRef>,
    /// Sem o campo (clientes anteriores): quem tem LLM fica com ele, quem não tem usa o global.
    #[serde(default)]
    model_source: Option<ModelSource>,
    #[serde(default)]
    phase: AgentPhase,
}

impl From<AgentDraftParams> for AgentDraft {
    fn from(p: AgentDraftParams) -> Self {
        let model_source = p.model_source.unwrap_or_else(|| ModelSource::of_saved(&p.models));
        AgentDraft {
            name: p.name,
            description: p.description,
            system_prompt: p.system_prompt,
            appearance: p.appearance,
            models: p.models,
            model_source,
            phase: p.phase,
        }
    }
}

/// Edição de um agente padrão: LLM (global ou específico) e instruções adicionais.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigureBuiltInParams {
    id: String,
    model_source: ModelSource,
    #[serde(default)]
    models: Vec<ModelRef>,
    #[serde(default)]
    extra_instructions: String,
}

#[derive(Deserialize)]
struct GlobalModelParams {
    model: Option<ModelRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateAgentParams {
    id: String,
    #[serde(flatten)]
    draft: AgentDraftParams,
}

/// Campos de uma fila personalizada: nome e agentes na ordem de atuação.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueDraftParams {
    name: String,
    agent_ids: Vec<String>,
    #[serde(flatten)]
    flow: QueueFlow,
}

impl From<QueueDraftParams> for QueueDraft {
    fn from(p: QueueDraftParams) -> Self {
        QueueDraft { name: p.name, agent_ids: p.agent_ids, flow: p.flow }
    }
}

#[derive(Deserialize)]
struct QueueFlowParams {
    id: String,
    #[serde(flatten)]
    flow: QueueFlow,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueOrderParams {
    agent_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateQueueParams {
    id: String,
    #[serde(flatten)]
    draft: QueueDraftParams,
}

#[derive(Deserialize)]
struct AgentModelsParams {
    id: String,
    models: Vec<ModelRef>,
}

#[derive(Deserialize)]
struct AgentIdParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestSshParams {
    kind: IntegrationKind,
    ssh_public_key_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveUserProfileParams {
    name: String,
    avatar_color: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveGitProfileParams {
    identities: Vec<HostIdentityParams>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostIdentityParams {
    kind: IntegrationKind,
    user_name: String,
    user_email: String,
    public_key_path: String,
    signing_key_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectIntegrationParams {
    kind: IntegrationKind,
    base_url: String,
    token: String,
}

#[derive(Deserialize)]
struct IntegrationKindParams {
    kind: IntegrationKind,
}

#[derive(Deserialize)]
struct GithubOwnerParams {
    owner: String,
    action: String,
    #[serde(default)]
    token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderIdParams {
    provider_id: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RunOverviewParams {
    /// Situação pedida; ausente = todas.
    activity: Option<RunActivity>,
    limit: Option<usize>,
    /// Conversas puladas (as das páginas anteriores); ausente = primeira página.
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ListConversationsParams {
    limit: Option<usize>,
    /// Último item da página anterior; ausente = primeira página.
    after: Option<ConversationCursor>,
}

#[derive(Deserialize)]
struct SearchConversationsParams {
    query: String,
}

#[derive(Deserialize)]
struct RenameConversationParams {
    id: String,
    title: String,
}

#[derive(Deserialize)]
struct AgentsMdGlobalParams {
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentsMdProviderParams {
    provider_id: String,
    source: AgentsMdSource,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolveApprovalParams {
    call_id: String,
    approved: bool,
    /// Aprovada com ajustes: os argumentos revisados pelo usuário (só nas ferramentas do app que aceitam).
    #[serde(default)]
    arguments: Option<Value>,
}

#[derive(Deserialize)]
struct McpServerDraftParams {
    draft: McpServerDraft,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpServerEnabledParams {
    id: String,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpToolAccessParams {
    id: String,
    tool: String,
    access: ToolAccess,
}

#[derive(Deserialize)]
struct McpServerTextParams {
    text: String,
}

#[derive(Deserialize)]
struct SetLanguageParams {
    language: LanguagePreference,
}

/// Serviços que o servidor JSON-RPC expõe.
pub struct CoreServices {
    pub chat: ChatService,
    pub catalog: Arc<CatalogService>,
    pub agents: Arc<AgentService>,
    pub agents_md: Arc<AgentsMdService>,
    pub attachments: AttachmentService,
    pub setup: Arc<SetupService>,
    pub tools: Arc<ToolHub>,
    pub mcp_servers: Arc<McpServerService>,
    pub repositories: Arc<RepositoryService>,
    pub merge_requests: Arc<MergeRequestService>,
    pub changes: ChangesService,
    pub tasks: TaskService,
    pub run_overview: RunOverviewService,
    pub preferences: PreferencesService,
}

pub struct JsonRpcServer {
    chat: ChatService,
    catalog: Arc<CatalogService>,
    agents: Arc<AgentService>,
    agents_md: Arc<AgentsMdService>,
    attachments: AttachmentService,
    setup: Arc<SetupService>,
    tools: Arc<ToolHub>,
    mcp_servers: Arc<McpServerService>,
    repositories: Arc<RepositoryService>,
    merge_requests: Arc<MergeRequestService>,
    changes: ChangesService,
    tasks: TaskService,
    run_overview: RunOverviewService,
    preferences: PreferencesService,
    out: OutboundWriter,
}

impl JsonRpcServer {
    pub fn new(services: CoreServices, out: OutboundWriter) -> Self {
        let CoreServices {
            chat,
            catalog,
            agents,
            agents_md,
            attachments,
            setup,
            tools,
            mcp_servers,
            repositories,
            merge_requests,
            changes,
            tasks,
            run_overview,
            preferences,
        } = services;
        Self {
            chat,
            catalog,
            agents,
            agents_md,
            attachments,
            setup,
            tools,
            mcp_servers,
            repositories,
            merge_requests,
            changes,
            tasks,
            run_overview,
            preferences,
            out,
        }
    }

    /// Lê requisições do stdin até EOF (o processo pai fechou o pipe).
    pub async fn serve(self: Arc<Self>) {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if line.trim().is_empty() {
                continue;
            }
            let server = self.clone();
            tokio::spawn(async move { server.handle_line(&line).await });
        }
    }

    async fn handle_line(&self, line: &str) {
        // Alguns processos pais (ex.: PowerShell) prefixam o fluxo com BOM UTF-8.
        let line = line.trim_start_matches('\u{feff}');
        let request: Request = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(e) => return self.reply_error(Value::Null, PARSE_ERROR, &format!("{}: {e}", tr("JSON inválido", "Invalid JSON"))),
        };
        let outcome = self.dispatch(&request.method, request.params).await;
        let Some(id) = request.id else { return };
        match outcome {
            Ok(result) => self.out.send(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
            Err(DispatchError::UnknownMethod) => {
                let message = match locale() {
                    Locale::PtBr => format!("método '{}' não existe", request.method),
                    Locale::En => format!("method '{}' does not exist", request.method),
                };
                self.reply_error(id, METHOD_NOT_FOUND, &message)
            }
            Err(DispatchError::App(e)) => self.reply_error(id, e.code(), &e.to_string()),
        }
    }

    async fn dispatch(&self, method: &str, params: Value) -> Result<Value, DispatchError> {
        let result = match method {
            "system.info" => json!({
                "name": "orquestra-core",
                "version": env!("CARGO_PKG_VERSION"),
                "protocolVersion": PROTOCOL_VERSION,
                "core": "rust",
            }),
            "providers.list" => to_json(self.catalog.list_providers()),
            "providers.effortScale" => to_json(self.catalog.effort_scale()),
            "agents.list" => to_json(self.agents.list()),
            "agents.create" => {
                to_json(self.agents.create(parse::<AgentDraftParams>(params)?.into())?)
            }
            "agents.update" => {
                let p: UpdateAgentParams = parse(params)?;
                to_json(self.agents.update(&p.id, p.draft.into())?)
            }
            "agents.setModels" => {
                let p: AgentModelsParams = parse(params)?;
                to_json(self.agents.set_models(&p.id, p.models)?)
            }
            "agents.configureBuiltIn" => {
                let p: ConfigureBuiltInParams = parse(params)?;
                let settings = BuiltInSettings { model_source: p.model_source, models: p.models, extra_instructions: p.extra_instructions };
                to_json(self.agents.configure_built_in(&p.id, settings)?)
            }
            "agents.globalModel" => to_json(self.agents.global_model()),
            "agents.setGlobalModel" => {
                let p: GlobalModelParams = parse(params)?;
                to_json(self.agents.set_global_model(p.model)?)
            }
            "agents.delete" => {
                let p: AgentIdParams = parse(params)?;
                to_json(self.agents.delete(&p.id)?)
            }
            "queues.list" => to_json(self.agents.list_queues()),
            "queues.validateOrder" => {
                let p: QueueOrderParams = parse(params)?;
                to_json(self.agents.validate_queue_order(&p.agent_ids)?)
            }
            "queues.create" => to_json(self.agents.create_queue(parse::<QueueDraftParams>(params)?.into())?),
            "queues.update" => {
                let p: UpdateQueueParams = parse(params)?;
                to_json(self.agents.update_queue(&p.id, p.draft.into())?)
            }
            "queues.setFlow" => {
                let p: QueueFlowParams = parse(params)?;
                to_json(self.agents.set_queue_flow(&p.id, p.flow)?)
            }
            "queues.delete" => {
                let p: AgentIdParams = parse(params)?;
                to_json(self.chat.delete_queue(&p.id)?)
            }
            "preferences.get" => to_json(self.preferences.view()),
            "preferences.setLanguage" => to_json(self.preferences.set_language(parse::<SetLanguageParams>(params)?.language)?),
            "agentsMd.get" => to_json(self.agents_md.view()),
            "agentsMd.setGlobal" => to_json(self.agents_md.set_global(&parse::<AgentsMdGlobalParams>(params)?.content)?),
            "agentsMd.setProvider" => {
                let p: AgentsMdProviderParams = parse(params)?;
                to_json(self.agents_md.set_provider(&p.provider_id, p.source, &p.content)?)
            }
            "conversations.list" => {
                let p: ListConversationsParams = parse_or_default(params)?;
                to_json(self.chat.list_conversations(p.limit, p.after.as_ref())?)
            }
            "conversations.search" => to_json(self.chat.search_conversations(&parse::<SearchConversationsParams>(params)?.query)?),
            "conversations.rename" => {
                let p: RenameConversationParams = parse(params)?;
                to_json(self.chat.rename_conversation(&p.id, &p.title)?)
            }
            "conversations.get" => {
                let p: IdParams = parse(params)?;
                to_json(self.chat.get_conversation(&p.id)?)
            }
            "conversations.olderMessages" => {
                let p: OlderMessagesParams = parse(params)?;
                to_json(self.chat.older_messages(&p.conversation_id, &p.before_message_id, p.limit)?)
            }
            "attachments.limits" => to_json(self.attachments.limits()),
            "attachments.add" => {
                let p: AddAttachmentParams = parse(params)?;
                to_json(self.attachments.add(&p.name, &p.data_base64)?)
            }
            "attachments.get" => to_json(self.attachments.content(&parse::<IdParams>(params)?.id)?),
            "attachments.discard" => json!({ "ok": self.attachments.discard(&parse::<IdParams>(params)?.id)? }),
            "conversations.delete" => {
                let p: IdParams = parse(params)?;
                self.chat.delete_conversation(&p.id)?;
                json!({ "ok": true })
            }
            "chat.send" => {
                let p: ChatSendParams = parse(params)?;
                to_json(self.chat.send(SendMessageCommand {
                    conversation_id: p.conversation_id,
                    queue_id: p.queue_id,
                    provider_id: p.provider_id,
                    model: p.model,
                    content: p.content,
                    attachment_ids: p.attachment_ids,
                    effort: p.effort,
                    permission_mode: p.permission_mode,
                    resume_agent_id: p.resume_agent_id,
                    after_recipient: p.after_recipient,
                    scope: p.scope,
                    direct_mention: p.direct_mention,
                    read_only: p.read_only,
                    routing: p.routing,
                    orchestrator: p.orchestrator,
                })?)
            }
            "orchestration.approvePlan" => {
                let p: ApprovePlanParams = parse(params)?;
                to_json(self.chat.approve_plan(&p.conversation_id, &p.repositories).await?)
            }
            "orchestration.discardPlan" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.chat.discard_plan(&p.conversation_id)?)
            }
            "orchestration.approveStep" => {
                let p: ApproveStepParams = parse(params)?;
                to_json(self.chat.approve_step(&p.conversation_id, &p.message_id)?)
            }
            "orchestration.discardStep" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.chat.discard_step(&p.conversation_id).await?)
            }
            "orchestration.resolveRecovery" => {
                let p: ResolveRecoveryParams = parse(params)?;
                to_json(self.chat.resolve_recovery(&p.conversation_id, p.choice).await?)
            }
            "orchestration.dismissBlocker" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.chat.dismiss_blocker(&p.conversation_id).await?)
            }
            "orchestration.resume" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.chat.resume(&p.conversation_id)?)
            }
            "orchestration.deliver" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.chat.deliver(&p.conversation_id)?)
            }
            "mergeRequests.list" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.merge_requests.list(&p.conversation_id).await?)
            }
            "runs.overview" => {
                let p: RunOverviewParams = parse_or_default(params)?;
                to_json(self.run_overview.page(p.activity, p.limit, p.offset)?)
            }
            "changes.list" => {
                let p: ChangesListParams = parse(params)?;
                to_json(self.changes.list(&p.conversation_id, &p.ranges).await?)
            }
            "task.find" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.tasks.find(&p.conversation_id).await?)
            }
            "task.requestReview" => {
                let p: ConversationIdParams = parse(params)?;
                to_json(self.tasks.request_review(&p.conversation_id).await?)
            }
            "task.addComment" => {
                let p: TaskCommentTextParams = parse(params)?;
                to_json(self.tasks.add_comment(&p.conversation_id, &p.text).await?)
            }
            "task.editComment" => {
                let p: TaskCommentEditParams = parse(params)?;
                to_json(self.tasks.edit_comment(&p.conversation_id, &p.comment_id, &p.text).await?)
            }
            "task.searchUsers" => {
                let p: QueryParams = parse(params)?;
                to_json(self.tasks.search_users(&p.query).await?)
            }
            "task.deleteComment" => {
                let p: TaskCommentParams = parse(params)?;
                to_json(self.tasks.delete_comment(&p.conversation_id, &p.comment_id).await?)
            }
            "mergeRequests.runJob" => {
                let p: RunJobParams = parse(params)?;
                to_json(self.merge_requests.run_job(&p.conversation_id, &p.project, p.iid, p.job_id, p.action).await?)
            }
            "mergeRequests.startPipeline" => {
                let p: MergeRequestParams = parse(params)?;
                to_json(self.merge_requests.start_pipeline(&p.conversation_id, &p.project, p.iid).await?)
            }
            "mergeRequests.setDraft" => {
                let p: SetDraftParams = parse(params)?;
                to_json(self.merge_requests.set_draft(&p.conversation_id, &p.project, p.iid, p.draft).await?)
            }
            "mergeRequests.close" => {
                let p: MergeRequestParams = parse(params)?;
                to_json(self.merge_requests.close(&p.conversation_id, &p.project, p.iid).await?)
            }
            "chat.cancel" => {
                let p: ConversationIdParams = parse(params)?;
                json!({ "ok": self.chat.cancel(&p.conversation_id) })
            }
            // Escolha automática: quem atende o pedido, sem executar nada (a tela envia a mensagem com a escolha).
            "orchestration.route" => {
                let p: RouteParams = parse(params)?;
                to_json(
                    self.chat
                        .route_request(RouteCommand {
                            request_id: p.request_id,
                            conversation_id: p.conversation_id,
                            queue_id: p.queue_id,
                            content: p.content,
                            resume: p.resume,
                            mention_default: p.mention_default,
                            model: p.model,
                            effort: p.effort,
                        })
                        .await?,
                )
            }
            "orchestration.cancelRoute" => {
                let p: RequestIdParams = parse(params)?;
                json!({ "ok": self.chat.cancel_route(&p.request_id) })
            }
            "orchestration.routerModels" => to_json(self.chat.router_models()),
            "setup.status" => to_json(self.setup.status()),
            "setup.detectGit" => to_json(self.setup.detect_git().await),
            "setup.testSsh" => {
                let p: TestSshParams = parse(params)?;
                to_json(self.setup.test_ssh(p.kind, &p.ssh_public_key_path).await?)
            }
            "setup.saveUserProfile" => {
                let p: SaveUserProfileParams = parse(params)?;
                to_json(self.setup.save_user_profile(&p.name, &p.avatar_color)?)
            }
            "setup.saveGitProfile" => {
                let p: SaveGitProfileParams = parse(params)?;
                let identities = p
                    .identities
                    .into_iter()
                    .map(|identity| HostIdentityCommand {
                        kind: identity.kind,
                        user_name: identity.user_name,
                        user_email: identity.user_email,
                        public_key_path: identity.public_key_path,
                        signing_key_id: identity.signing_key_id,
                    })
                    .collect();
                to_json(self.setup.save_git_profile(SaveGitProfileCommand { identities }).await?)
            }
            "setup.finishRepositories" => to_json(self.setup.finish_repositories_step()?),
            "setup.githubOwnerToken" => {
                let p: GithubOwnerParams = parse(params)?;
                to_json(self.setup.github_owner_token(&p.owner, &p.action, &p.token).await?)
            }
            "setup.connectIntegration" => {
                let p: ConnectIntegrationParams = parse(params)?;
                to_json(self.setup.connect_integration(p.kind, &p.base_url, &p.token).await?)
            }
            "setup.removeIntegration" => {
                let p: IntegrationKindParams = parse(params)?;
                to_json(self.setup.remove_integration(p.kind)?)
            }
            "setup.testIntegration" => {
                let p: IntegrationKindParams = parse(params)?;
                to_json(self.setup.test_integration(p.kind).await?)
            }
            "setup.testProvider" => {
                let p: ProviderIdParams = parse(params)?;
                to_json(self.setup.test_provider(&p.provider_id).await?)
            }
            "setup.signInProvider" => {
                let p: ProviderIdParams = parse(params)?;
                to_json(self.setup.sign_in_provider(&p.provider_id).await?)
            }
            "setup.cancelSignIn" => {
                let p: ProviderIdParams = parse(params)?;
                to_json(self.setup.cancel_sign_in(&p.provider_id))
            }
            "tools.catalog" => to_json(self.tools.catalog().await),
            "tools.resolveApproval" => {
                let p: ResolveApprovalParams = parse(params)?;
                let ok = match p.arguments.filter(|_| p.approved) {
                    Some(arguments) => self.tools.approve_with_arguments(&p.call_id, arguments).map_err(AppError::RuleViolated)?,
                    None => self.tools.resolve_approval(&p.call_id, p.approved),
                };
                json!({ "ok": ok })
            }
            "mcpServers.list" => to_json(self.mcp_servers.list().await),
            "mcpServers.save" => to_json(self.mcp_servers.save(parse::<McpServerDraftParams>(params)?.draft).await?),
            "mcpServers.remove" => {
                self.mcp_servers.remove(&parse::<IdParams>(params)?.id).await?;
                json!({ "ok": true })
            }
            "mcpServers.setEnabled" => {
                let p: McpServerEnabledParams = parse(params)?;
                to_json(self.mcp_servers.set_enabled(&p.id, p.enabled).await?)
            }
            "mcpServers.setToolAccess" => {
                let p: McpToolAccessParams = parse(params)?;
                to_json(self.mcp_servers.set_tool_access(&p.id, &p.tool, p.access)?)
            }
            "mcpServers.reconnect" => to_json(self.mcp_servers.reconnect(&parse::<IdParams>(params)?.id).await?),
            "mcpServers.parse" => to_json(self.mcp_servers.parse(&parse::<McpServerTextParams>(params)?.text)?),
            "repositories.overview" => to_json(self.repositories.overview().await),
            "repositories.rescan" => to_json(self.repositories.rescan().await),
            "repositories.setRoots" => to_json(self.repositories.set_roots(&parse::<RepositoryRootsParams>(params)?.roots).await?),
            _ => return Err(DispatchError::UnknownMethod),
        };
        Ok(result)
    }

    fn reply_error(&self, id: Value, code: i64, message: &str) {
        self.out.send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
    }
}

enum DispatchError {
    UnknownMethod,
    App(AppError),
}

impl From<AppError> for DispatchError {
    fn from(e: AppError) -> Self {
        DispatchError::App(e)
    }
}

fn parse<T: DeserializeOwned>(params: Value) -> Result<T, AppError> {
    serde_json::from_value(params).map_err(|e| AppError::InvalidParams(e.to_string()))
}

/// Parâmetros opcionais: ausentes (null) valem o padrão.
fn parse_or_default<T: DeserializeOwned + Default>(params: Value) -> Result<T, AppError> {
    if params.is_null() {
        return Ok(T::default());
    }
    parse(params)
}

fn to_json<T: serde::Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}
