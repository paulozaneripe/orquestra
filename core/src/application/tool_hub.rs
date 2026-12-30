//! Central de ferramentas dos agentes. Cada resposta recebe uma sessão: um token que a CLI do provedor usa no servidor
//! local do Orquestra e que liga as chamadas à conversa. Passam por aqui as ferramentas do servidor MCP (GitLab e
//! YouTrack, executadas pelas fontes de ferramentas, e as dos servidores MCP personalizados) e as das próprias CLIs
//! (arquivos, terminal, git), que o hook da CLI submete antes de rodar. A regra é uma só: a do modo de permissão da
//! conversa, com a aprovação no chat.
use std::time::Duration;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::oneshot;

use crate::application::app_tools::{AppTool, AppTools, TOOL_PREFIX as APP_TOOL_PREFIX};
use crate::application::events::CoreEvent;
use crate::application::mcp_server_service::McpServerService;
use crate::application::ports::{
    EventPublisher, IntegrationAccess, ToolCallLog, ToolDefinition, ToolEndpoint, ToolOutput, ToolSource, TOOL_CALL_TIMEOUT_SECS,
};
use crate::application::setup_service::SetupService;
use crate::domain::effort::PermissionMode;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::setup::IntegrationKind;
use crate::domain::tools::{self, PublishingApproval, ToolAccess, ToolActivity, ToolCallStatus, ToolDecision, ToolFamily, ToolPreview};

/// Resultado que o agente lê quando o modo de planejamento barra uma ação.
const PLAN_MODE_REFUSAL_PT_BR: &str = "Recusado: a conversa está no modo de planejamento, que não altera nada (arquivos, comandos ou \
serviços). Descreva a ação na resposta em vez de executá-la.";
const PLAN_MODE_REFUSAL_EN: &str = "Refused: the conversation is in plan mode, which changes nothing (files, commands or services). \
Describe the action in your answer instead of running it.";
const USER_REFUSAL_PT_BR: &str = "O usuário negou esta ação. Não tente de novo: siga sem ela ou pergunte o que fazer.";
const USER_REFUSAL_EN: &str = "The user denied this action. Do not try again: continue without it or ask what to do.";
const CLOSED_REFUSAL_PT_BR: &str = "A resposta terminou antes da aprovação.";
const CLOSED_REFUSAL_EN: &str = "The reply ended before the approval.";
const EXPIRED_REFUSAL_PT_BR: &str = "A aprovação não veio a tempo: a ação não foi executada.";
const EXPIRED_REFUSAL_EN: &str = "The approval did not come in time: the action was not run.";

fn scoped_request_refusal() -> &'static str {
    tr(
        "Este pedido foi só para parte da fila e não publica: commit, push e escrever no GitLab, GitHub ou YouTrack ficam para \
         a publicação.",
        "This request was for part of the queue only and doesn't publish: commit, push and writing to GitLab, GitHub or YouTrack \
         are left for publishing.",
    )
}

/// Escreve num serviço (MR, comentário...) ou é um comando que grava o histórico, envia ao remoto ou usa `gh`/`glab`.
fn sends_work_out(activity: &ToolActivity) -> bool {
    if activity.access == ToolAccess::Write {
        return true;
    }
    let command = activity.arguments.get("command").and_then(Value::as_str);
    matches!(activity.family, ToolFamily::Git | ToolFamily::Terminal) && command.is_some_and(tools::sends_work_out)
}

fn plan_mode_refusal() -> &'static str {
    tr(PLAN_MODE_REFUSAL_PT_BR, PLAN_MODE_REFUSAL_EN)
}

fn user_refusal() -> &'static str {
    tr(USER_REFUSAL_PT_BR, USER_REFUSAL_EN)
}

fn closed_refusal() -> &'static str {
    tr(CLOSED_REFUSAL_PT_BR, CLOSED_REFUSAL_EN)
}

fn expired_refusal() -> &'static str {
    tr(EXPIRED_REFUSAL_PT_BR, EXPIRED_REFUSAL_EN)
}

/// Resultado que o agente lê quando pede uma ferramenta que não existe.
fn unknown_tool(name: &str) -> ToolOutput {
    ToolOutput::error(match locale() {
        Locale::PtBr => format!("A ferramenta '{name}' não existe."),
        Locale::En => format!("The tool '{name}' does not exist."),
    })
}
/// Quanto uma aprovação espera. Fica abaixo do limite que as CLIs dão às ferramentas e ao hook
/// (`TOOL_CALL_TIMEOUT_SECS`): a ação é recusada aqui antes de a CLI desistir de esperar (o que, no hook, a deixaria seguir).
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(TOOL_CALL_TIMEOUT_SECS - 120);

/// Endereço e token das integrações conectadas (a configuração inicial guarda os dois).
pub trait IntegrationCredentials: Send + Sync {
    fn for_owner(&self, kind: IntegrationKind, _owner: &str) -> Result<Option<IntegrationAccess>, String> {
        self.access(kind)
    }
    fn access(&self, kind: IntegrationKind) -> Result<Option<IntegrationAccess>, String>;
}

pub fn project_owner(project: &str) -> &str {
    project.trim().trim_matches('/').split_once('/').map_or("", |(owner, _)| owner)
}

impl IntegrationCredentials for SetupService {
    fn for_owner(&self, kind: IntegrationKind, owner: &str) -> Result<Option<IntegrationAccess>, String> {
        self.owner_access(kind, owner)
    }
    fn access(&self, kind: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
        self.integration_access(kind)
    }
}

/// De quem são as chamadas de uma sessão.
#[derive(Debug, Clone)]
pub struct ToolSessionContext {
    pub conversation_id: String,
    /// Resposta em andamento: a interface mostra as chamadas nela.
    pub message_id: String,
    pub permission_mode: PermissionMode,
    /// A preferência de aprovação da publicação quando a resposta começou.
    pub publishing_approval: PublishingApproval,
    /// Recebe as ferramentas do próprio Orquestra (criar agentes, filas e servidores MCP): só o chat livre.
    pub offers_app_tools: bool,
    /// Só o Publicador chamado no chat pode oferecer criação, sempre com aprovação.
    pub publisher_chat: bool,
    /// Pode levar o trabalho adiante: commit, push e as ferramentas que escrevem no GitLab, GitHub ou YouTrack. Falso num
    /// pedido com escopo (`RequestScope`), que não publica: a recusa vem antes do modo de permissão.
    pub allows_sending_out: bool,
}

/// Endereços do servidor local, para as CLIs.
#[derive(Debug, Clone)]
pub struct ToolServerAddress {
    pub mcp_url: String,
    pub hook_url: String,
    /// O mesmo hook para as respostas em inglês: o hook roda num processo à parte, sem as preferências, e o endereço é o
    /// que diz a ele em que idioma escrever o aviso de quando o núcleo não responde.
    pub english_hook_url: String,
}

/// Ferramenta própria de uma CLI que o hook submete antes de rodar.
#[derive(Debug, Clone)]
pub struct CliToolCall {
    /// Identificador da CLI para a chamada: liga o aviso de fim (`finish_cli_call`) ao pedido.
    pub id: String,
    pub tool: String,
    pub family: ToolFamily,
    pub access: ToolAccess,
    pub arguments: Value,
    pub preview: ToolPreview,
}

/// Decisão sobre uma ferramenta própria da CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliVerdict {
    Allow,
    /// Barrada: o motivo vai ao agente.
    Refuse(&'static str),
}

/// Falha que não é da ferramenta: o servidor MCP responde com erro de protocolo.
#[derive(Debug, PartialEq, Eq)]
pub enum ToolHubError {
    /// Token desconhecido ou de uma resposta que já terminou.
    UnknownSession,
}

/// Ferramenta como o servidor MCP a oferece: o nome leva o prefixo da integração (`gitlab_list_merge_requests`).
#[derive(Debug, Clone, PartialEq)]
pub struct OfferedTool {
    pub name: String,
    pub definition: ToolDefinition,
}

/// Ferramentas de uma integração, para a tela de configurações.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolGroup {
    pub integration: IntegrationKind,
    pub label: &'static str,
    pub connected: bool,
    /// Por que a lista não veio (serviço fora do ar, token recusado...).
    pub error: Option<String>,
    pub tools: Vec<ToolSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSummary {
    pub name: String,
    pub description: String,
    pub access: ToolAccess,
}

/// Resposta do usuário a uma aprovação (ou o fim da resposta antes dela). Aprovada, pode trazer os argumentos que o
/// usuário ajustou antes de aprovar (só nas ferramentas do app que aceitam, `AppTool::accepts_edited_arguments`).
#[derive(Debug, Clone, PartialEq)]
enum ApprovalAnswer {
    Approved(Option<Value>),
    Denied,
    Closed,
    Expired,
}

struct PendingApproval {
    token: String,
    activity: ToolActivity,
    answer: oneshot::Sender<ApprovalAnswer>,
}

pub struct ToolHub {
    sources: Vec<Arc<dyn ToolSource>>,
    /// Servidores MCP personalizados (sem eles, só as integrações).
    custom_servers: Option<Arc<McpServerService>>,
    /// Ferramentas do próprio Orquestra, para as sessões que as recebem.
    app_tools: Option<Arc<AppTools>>,
    credentials: Arc<dyn IntegrationCredentials>,
    events: Arc<dyn EventPublisher>,
    /// Sem histórico (testes), as chamadas só aparecem na tela enquanto a resposta roda.
    call_log: Option<Arc<dyn ToolCallLog>>,
    /// Endereço do servidor local; vazio até o servidor subir (sem ele, as respostas seguem sem ferramentas).
    server: OnceLock<ToolServerAddress>,
    sessions: Mutex<HashMap<String, ToolSessionContext>>,
    approvals: Mutex<HashMap<String, PendingApproval>>,
    /// Ferramentas das CLIs liberadas e ainda rodando, pelo token e pelo id da CLI: esperam o aviso de fim do hook.
    running: Mutex<HashMap<(String, String), ToolActivity>>,
    /// Ferramentas de cada integração, pelo endereço do serviço e pelo idioma (as descrições seguem o idioma em uso): a
    /// lista só muda com a versão do serviço.
    definitions: tokio::sync::Mutex<HashMap<IntegrationKind, (String, Locale, Vec<ToolDefinition>)>>,
}

impl ToolHub {
    pub fn new(sources: Vec<Arc<dyn ToolSource>>, credentials: Arc<dyn IntegrationCredentials>, events: Arc<dyn EventPublisher>) -> Self {
        Self {
            sources,
            custom_servers: None,
            app_tools: None,
            credentials,
            events,
            call_log: None,
            server: OnceLock::new(),
            sessions: Mutex::default(),
            approvals: Mutex::default(),
            running: Mutex::default(),
            definitions: tokio::sync::Mutex::default(),
        }
    }

    /// Integrações com credencial salva, na ordem da tela (GitLab, GitHub, YouTrack): só as ferramentas delas chegam aos
    /// agentes, e o roteiro da fila só cita estas.
    pub fn connected_integrations(&self) -> Vec<IntegrationKind> {
        [IntegrationKind::Gitlab, IntegrationKind::Github, IntegrationKind::Youtrack]
            .into_iter()
            .filter(|kind| matches!(self.credentials.access(*kind), Ok(Some(_))))
            .collect()
    }

    /// Oferece também as ferramentas dos servidores MCP personalizados ligados.
    pub fn with_custom_servers(mut self, servers: Arc<McpServerService>) -> Self {
        self.custom_servers = Some(servers);
        self
    }

    /// Oferece também as ferramentas do próprio Orquestra às sessões que as recebem (chat livre).
    pub fn with_app_tools(mut self, tools: Arc<AppTools>) -> Self {
        self.app_tools = Some(tools);
        self
    }

    /// Grava cada passo das chamadas no histórico da conversa.
    pub fn with_call_log(mut self, log: Arc<dyn ToolCallLog>) -> Self {
        self.call_log = Some(log);
        self
    }

    /// O servidor local subiu neste endereço: as próximas respostas recebem ferramentas.
    pub fn serve_at(&self, address: ToolServerAddress) {
        let _ = self.server.set(address);
    }

    /// Sessão de uma resposta: vale até o retorno ser solto (fim da resposta), e então as aprovações pendentes caem.
    pub fn open_session(self: &Arc<Self>, context: ToolSessionContext) -> ToolSession {
        let token = uuid::Uuid::new_v4().simple().to_string();
        self.sessions.lock().unwrap().insert(token.clone(), context);
        ToolSession { hub: self.clone(), token }
    }

    pub fn has_session(&self, token: &str) -> bool {
        self.sessions.lock().unwrap().contains_key(token)
    }

    /// Ferramentas das integrações conectadas e dos servidores personalizados ligados. Um serviço fora do ar não impede os
    /// outros.
    pub async fn list_tools(&self, token: &str) -> Result<Vec<OfferedTool>, ToolHubError> {
        let context = self.session(token)?;
        let mut offered = Vec::new();
        if let Some(app_tools) = self.app_tools.as_ref().filter(|_| context.offers_app_tools) {
            offered.extend(
                app_tools
                    .definitions()
                    .into_iter()
                    .map(|definition| OfferedTool { name: format!("{APP_TOOL_PREFIX}_{}", definition.name), definition }),
            );
        }
        for source in &self.sources {
            let Ok(Some((_, definitions))) = self.definitions_of(source.as_ref(), "").await else { continue };
            offered.extend(definitions.into_iter()
                .filter(|d| d.name != "create_repository" || context.publisher_chat)
                .map(|definition| OfferedTool { name: offered_name(source.kind(), &definition.name), definition }));
        }
        if let Some(servers) = &self.custom_servers {
            for (server, definitions) in servers.offered_tools().await {
                offered.extend(
                    definitions.into_iter().map(|definition| OfferedTool { name: format!("{}_{}", server.prefix, definition.name), definition }),
                );
            }
        }
        Ok(offered)
    }

    /// Executa a ferramenta conforme o modo de permissão da conversa. Falhas da ferramenta voltam ao agente no resultado.
    pub async fn call_tool(&self, token: &str, name: &str, arguments: Value) -> Result<ToolOutput, ToolHubError> {
        let context = self.session(token)?;
        if let Some(tool) = name.strip_prefix(&format!("{APP_TOOL_PREFIX}_")) {
            return Ok(self.call_app_tool(token, &context, tool, arguments).await);
        }
        let Some((source, tool)) = self.sources.iter().find_map(|s| name.strip_prefix(&format!("{}_", s.kind().tool_prefix())).map(|t| (s, t))) else {
            return Ok(self.call_custom_tool(token, &context, name, arguments).await);
        };
        let kind = source.kind();
        let creating = tool == "create_repository" && kind.is_code_host();
        if creating && !context.publisher_chat {
            return Ok(unknown_tool(name));
        }
        let owner = if creating {
            arguments.get("namespace").and_then(Value::as_str).unwrap_or("").trim()
        } else {
            project_owner(arguments.get("project").and_then(Value::as_str).unwrap_or(""))
        };
        let (access, definitions) = match self.definitions_of(source.as_ref(), owner).await {
            Ok(Some(found)) => found,
            Ok(None) => {
                return Ok(ToolOutput::error(match locale() {
                    Locale::PtBr => format!("O {} não está conectado ao Orquestra.", kind.label()),
                    Locale::En => format!("{} is not connected to Orquestra.", kind.label()),
                }));
            }
            Err(error) => return Ok(ToolOutput::error(error)),
        };
        let Some(definition) = definitions.iter().find(|d| d.name == tool) else {
            return Ok(unknown_tool(name));
        };
        let mut activity = ToolActivity {
            conversation_id: context.conversation_id,
            message_id: context.message_id,
            call_id: uuid::Uuid::new_v4().to_string(),
            family: kind.into(),
            source: None,
            tool: tool.to_string(),
            access: definition.access,
            status: ToolCallStatus::Running,
            arguments: arguments.clone(),
            preview: None,
            detail: None,
        };
        let approval = if creating { PublishingApproval::Always } else { context.publishing_approval };
        if let CliVerdict::Refuse(reason) = self.authorize(token, context.permission_mode, approval, &activity).await {
            return Ok(ToolOutput::error(reason));
        }

        let output = source.call_tool(&access, tool, arguments).await.unwrap_or_else(ToolOutput::error);
        activity.detail = output.is_error.then(|| first_text(&output.content));
        let status = if output.is_error { ToolCallStatus::Failed } else { ToolCallStatus::Done };
        self.publish(&activity, status, activity.detail.as_deref());
        Ok(output)
    }

    /// Ferramenta do próprio Orquestra. Os argumentos são conferidos antes (o usuário só aprova o que pode ser criado) e
    /// criar segue o modo de permissão como as escritas nos serviços: pergunta, roda direto ao ignorar permissões ou, ao só
    /// planejar, é recusado.
    async fn call_app_tool(&self, token: &str, context: &ToolSessionContext, tool: &str, arguments: Value) -> ToolOutput {
        let full_name = format!("{APP_TOOL_PREFIX}_{tool}");
        let Some(app_tools) = self.app_tools.as_ref().filter(|_| context.offers_app_tools) else { return unknown_tool(&full_name) };
        let Some(app_tool) = AppTool::from_name(tool) else { return unknown_tool(&full_name) };
        let prepared = match app_tools.prepare(app_tool, arguments.clone()) {
            Ok(prepared) => prepared,
            Err(reason) => return ToolOutput::error(reason),
        };
        let mut activity = ToolActivity {
            conversation_id: context.conversation_id.clone(),
            message_id: context.message_id.clone(),
            call_id: uuid::Uuid::new_v4().to_string(),
            family: ToolFamily::Orquestra,
            source: None,
            tool: tool.to_string(),
            access: app_tool.access(),
            status: ToolCallStatus::Running,
            arguments,
            preview: prepared.preview.clone(),
            detail: None,
        };
        let by_mode = PublishingApproval::ByPermissionMode;
        let prepared = match self.authorize_editable(token, context.permission_mode, by_mode, &activity).await {
            Err(reason) => return ToolOutput::error(reason),
            Ok(None) => prepared,
            // O usuário ajustou no editor antes de aprovar (conferido em `approve_with_arguments`): vale o que ele aprovou, e
            // o histórico mostra a versão dele.
            Ok(Some(edited)) => match app_tools.prepare(app_tool, edited.clone()) {
                Ok(edited_call) => {
                    activity.arguments = edited;
                    activity.preview = edited_call.preview.clone();
                    edited_call
                }
                Err(reason) => {
                    self.publish(&activity, ToolCallStatus::Failed, Some(&reason));
                    return ToolOutput::error(reason);
                }
            },
        };
        let output = app_tools.run(prepared).await;
        activity.detail = output.is_error.then(|| first_text(&output.content));
        let status = if output.is_error { ToolCallStatus::Failed } else { ToolCallStatus::Done };
        self.publish(&activity, status, activity.detail.as_deref());
        output
    }

    /// Ferramenta de um servidor MCP personalizado: a mesma regra de aprovação das integrações.
    async fn call_custom_tool(&self, token: &str, context: &ToolSessionContext, name: &str, arguments: Value) -> ToolOutput {
        let Some(servers) = &self.custom_servers else { return unknown_tool(name) };
        let Some((server, tool)) = servers.find_tool(name) else { return unknown_tool(name) };
        let Some(definition) = servers.definition_of(&server, &tool) else { return unknown_tool(name) };
        let mut activity = ToolActivity {
            conversation_id: context.conversation_id.clone(),
            message_id: context.message_id.clone(),
            call_id: uuid::Uuid::new_v4().to_string(),
            family: ToolFamily::Mcp,
            source: Some(server.name.clone()),
            tool: tool.clone(),
            access: definition.access,
            status: ToolCallStatus::Running,
            arguments: arguments.clone(),
            preview: None,
            detail: None,
        };
        if let CliVerdict::Refuse(reason) = self.authorize(token, context.permission_mode, context.publishing_approval, &activity).await {
            return ToolOutput::error(reason);
        }
        let output = servers.call(&server, &tool, arguments).await.unwrap_or_else(ToolOutput::error);
        activity.detail = output.is_error.then(|| first_text(&output.content));
        let status = if output.is_error { ToolCallStatus::Failed } else { ToolCallStatus::Done };
        self.publish(&activity, status, activity.detail.as_deref());
        output
    }

    /// O hook da CLI pede para rodar uma ferramenta própria dela. Liberada, a chamada fica rodando até `finish_cli_call`.
    pub async fn review_cli_call(&self, token: &str, call: CliToolCall) -> Result<CliVerdict, ToolHubError> {
        let context = self.session(token)?;
        let activity = ToolActivity {
            conversation_id: context.conversation_id,
            message_id: context.message_id,
            call_id: uuid::Uuid::new_v4().to_string(),
            family: call.family,
            source: None,
            tool: call.tool,
            access: call.access,
            status: ToolCallStatus::Running,
            arguments: call.arguments,
            preview: Some(call.preview),
            detail: None,
        };
        let verdict = self.authorize(token, context.permission_mode, context.publishing_approval, &activity).await;
        if verdict == CliVerdict::Allow {
            self.running.lock().unwrap().insert((token.to_string(), call.id), activity);
        }
        Ok(verdict)
    }

    /// A CLI terminou uma ferramenta própria liberada por `review_cli_call`: com `failure`, ela falhou.
    pub fn finish_cli_call(&self, token: &str, id: &str, failure: Option<String>) {
        let Some(activity) = self.running.lock().unwrap().remove(&(token.to_string(), id.to_string())) else { return };
        let status = if failure.is_some() { ToolCallStatus::Failed } else { ToolCallStatus::Done };
        self.publish(&activity, status, failure.as_deref());
    }

    /// Resposta do usuário a uma aprovação. `false` = a chamada não está mais esperando (já respondida ou encerrada).
    pub fn resolve_approval(&self, call_id: &str, approved: bool) -> bool {
        let Some(pending) = self.approvals.lock().unwrap().remove(call_id) else { return false };
        let (answer, status, detail) = if approved {
            (ApprovalAnswer::Approved(None), ToolCallStatus::Running, None)
        } else {
            (ApprovalAnswer::Denied, ToolCallStatus::Denied, Some(tr("Negada pelo usuário.", "Denied by the user.")))
        };
        self.publish(&pending.activity, status, detail);
        let _ = pending.answer.send(answer);
        true
    }

    /// Aprovação com os argumentos que o usuário ajustou (a fila revisada no editor antes de criar). Só vale para as
    /// ferramentas do app que aceitam ajuste, e os argumentos passam pelas mesmas validações antes: recusados, a chamada
    /// continua esperando, para o usuário corrigir. `Ok(false)` = a chamada não está mais esperando.
    pub fn approve_with_arguments(&self, call_id: &str, arguments: Value) -> Result<bool, String> {
        let mut approvals = self.approvals.lock().unwrap();
        let Some(pending) = approvals.get(call_id) else { return Ok(false) };
        let tool = AppTool::from_name(&pending.activity.tool).filter(|_| pending.activity.family == ToolFamily::Orquestra);
        let tool = tool.filter(|tool| tool.accepts_edited_arguments()).ok_or_else(|| {
            tr("Esta chamada não aceita ajustes: aprove ou negue.", "This call doesn't accept adjustments: approve or deny it.").to_string()
        })?;
        let app_tools = self.app_tools.as_ref().ok_or_else(|| tr("Ferramentas do app indisponíveis.", "App tools unavailable.").to_string())?;
        app_tools.prepare(tool, arguments.clone())?;
        let pending = approvals.remove(call_id).expect("conferida acima, com a trava");
        drop(approvals);
        self.publish(&pending.activity, ToolCallStatus::Running, None);
        let _ = pending.answer.send(ApprovalAnswer::Approved(Some(arguments)));
        Ok(true)
    }

    /// Ferramentas de cada integração, para a tela de configurações.
    pub async fn catalog(&self) -> Vec<ToolGroup> {
        let mut groups = Vec::new();
        for source in &self.sources {
            let kind = source.kind();
            let (connected, error, definitions) = match self.definitions_of(source.as_ref(), "").await {
                Ok(Some((_, definitions))) => (true, None, definitions),
                Ok(None) => (false, None, Vec::new()),
                Err(error) => (true, Some(error), Vec::new()),
            };
            let tools = definitions
                .into_iter()
                .map(|d| ToolSummary { name: d.name, description: d.summary.unwrap_or(d.description), access: d.access })
                .collect();
            groups.push(ToolGroup { integration: kind, label: kind.label(), connected, error, tools });
        }
        groups
    }

    fn session(&self, token: &str) -> Result<ToolSessionContext, ToolHubError> {
        self.sessions.lock().unwrap().get(token).cloned().ok_or(ToolHubError::UnknownSession)
    }

    /// Acesso e ferramentas de uma integração; `None` = não conectada.
    async fn definitions_of(&self, source: &dyn ToolSource, owner: &str) -> Result<Option<(IntegrationAccess, Vec<ToolDefinition>)>, String> {
        let kind = source.kind();
        let Some(access) = self.credentials.for_owner(kind, owner)? else { return Ok(None) };
        let language = locale();
        let mut cache = self.definitions.lock().await;
        if let Some((_, _, definitions)) = cache.get(&kind).filter(|(base_url, cached, _)| *base_url == access.base_url && *cached == language) {
            return Ok(Some((access, definitions.clone())));
        }
        let definitions = source.list_tools(&access).await.map_err(|error| {
            eprintln!("[orquestra-core] ferramentas do {} indisponíveis: {error}", kind.label());
            error
        })?;
        cache.insert(kind, (access.base_url.clone(), language, definitions.clone()));
        Ok(Some((access, definitions)))
    }

    /// Aplica o modo de permissão da conversa e a preferência da publicação à chamada e publica o andamento dela no chat.
    async fn authorize(&self, token: &str, mode: PermissionMode, publishing: PublishingApproval, activity: &ToolActivity) -> CliVerdict {
        match self.authorize_editable(token, mode, publishing, activity).await {
            Ok(_) => CliVerdict::Allow,
            Err(reason) => CliVerdict::Refuse(reason),
        }
    }

    /// `authorize` que devolve, liberada, os argumentos que o usuário ajustou ao aprovar (`None`: os do LLM).
    async fn authorize_editable(
        &self,
        token: &str,
        mode: PermissionMode,
        publishing: PublishingApproval,
        activity: &ToolActivity,
    ) -> Result<Option<Value>, &'static str> {
        let context = self.session(token).ok();
        let creating = context.as_ref().is_some_and(|c| c.publisher_chat)
            && activity.tool == "create_repository" && activity.access == ToolAccess::Write
            && matches!(activity.family, ToolFamily::Github | ToolFamily::Gitlab);
        if context.is_some_and(|c| !c.allows_sending_out) && !creating && sends_work_out(activity) {
            self.publish(activity, ToolCallStatus::Denied, Some(scoped_request_refusal()));
            return Err(scoped_request_refusal());
        }
        match mode.decide(activity.access, publishing) {
            ToolDecision::Allow => {
                self.publish(activity, ToolCallStatus::Running, None);
                Ok(None)
            }
            ToolDecision::Deny => {
                self.publish(activity, ToolCallStatus::Denied, Some(plan_mode_refusal()));
                Err(plan_mode_refusal())
            }
            ToolDecision::Ask => match self.ask_approval(token, activity).await {
                ApprovalAnswer::Approved(edited) => Ok(edited),
                ApprovalAnswer::Denied => Err(user_refusal()),
                ApprovalAnswer::Closed => Err(closed_refusal()),
                ApprovalAnswer::Expired => Err(expired_refusal()),
            },
        }
    }

    /// Mostra a chamada no chat e espera o usuário, o fim da resposta ou o prazo da aprovação.
    async fn ask_approval(&self, token: &str, activity: &ToolActivity) -> ApprovalAnswer {
        self.ask_approval_within(token, activity, APPROVAL_TIMEOUT).await
    }

    async fn ask_approval_within(&self, token: &str, activity: &ToolActivity, limit: Duration) -> ApprovalAnswer {
        let (answer, mut waiting) = oneshot::channel();
        let pending = PendingApproval { token: token.to_string(), activity: activity.clone(), answer };
        self.approvals.lock().unwrap().insert(activity.call_id.clone(), pending);
        self.publish(activity, ToolCallStatus::AwaitingApproval, None);
        if let Ok(answer) = tokio::time::timeout(limit, &mut waiting).await {
            return answer.unwrap_or(ApprovalAnswer::Closed);
        }
        // O prazo venceu; se o usuário respondeu nesse meio-tempo, vale a resposta dele.
        if self.approvals.lock().unwrap().remove(&activity.call_id).is_none() {
            return waiting.await.unwrap_or(ApprovalAnswer::Closed);
        }
        self.publish(activity, ToolCallStatus::Denied, Some(expired_refusal()));
        ApprovalAnswer::Expired
    }

    /// Grava o passo no histórico e avisa a tela. Uma falha ao gravar não para a chamada: ela só não fica no histórico.
    fn publish(&self, activity: &ToolActivity, status: ToolCallStatus, detail: Option<&str>) {
        let step = ToolActivity { status, detail: detail.map(str::to_string), ..activity.clone() };
        if let Some(Err(error)) = self.call_log.as_ref().map(|log| log.record(&step)) {
            eprintln!("[orquestra-core] chamada de ferramenta não gravada no histórico: {error}");
        }
        self.events.publish(CoreEvent::ToolActivity(step));
    }

    /// Fim da resposta: o token deixa de valer e as aprovações que ainda esperavam caem.
    fn close_session(&self, token: &str) {
        self.sessions.lock().unwrap().remove(token);
        let closed: Vec<PendingApproval> = {
            let mut approvals = self.approvals.lock().unwrap();
            let ids: Vec<String> = approvals.iter().filter(|(_, p)| p.token == token).map(|(id, _)| id.clone()).collect();
            ids.iter().filter_map(|id| approvals.remove(id)).collect()
        };
        for pending in closed {
            self.publish(&pending.activity, ToolCallStatus::Denied, Some(closed_refusal()));
            let _ = pending.answer.send(ApprovalAnswer::Closed);
        }
        // Ferramentas das CLIs sem aviso de fim: a CLI terminou junto com a resposta.
        let finished: Vec<ToolActivity> = {
            let mut running = self.running.lock().unwrap();
            let keys: Vec<(String, String)> = running.keys().filter(|(owner, _)| owner == token).cloned().collect();
            keys.iter().filter_map(|key| running.remove(key)).collect()
        };
        for activity in finished {
            self.publish(&activity, ToolCallStatus::Done, None);
        }
    }
}

#[cfg(test)]
impl ToolHub {
    /// Central sem integrações nem servidor, para os testes de outros serviços: as respostas seguem sem ferramentas.
    pub fn offline() -> Arc<Self> {
        struct NoIntegrations;
        impl IntegrationCredentials for NoIntegrations {
            fn access(&self, _: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
                Ok(None)
            }
        }
        struct Silent;
        impl EventPublisher for Silent {
            fn publish(&self, _: CoreEvent) {}
        }
        Arc::new(Self::new(Vec::new(), Arc::new(NoIntegrations), Arc::new(Silent)))
    }
}

/// Sessão de ferramentas de uma resposta; soltá-la encerra o token.
pub struct ToolSession {
    hub: Arc<ToolHub>,
    token: String,
}

impl ToolSession {
    /// `None` quando o servidor local não subiu: a resposta segue sem ferramentas. O hook recebe o endereço do idioma em uso.
    pub fn endpoint(&self) -> Option<ToolEndpoint> {
        self.hub.server.get().map(|server| ToolEndpoint {
            url: server.mcp_url.clone(),
            hook_url: match locale() {
                Locale::PtBr => server.hook_url.clone(),
                Locale::En => server.english_hook_url.clone(),
            },
            token: self.token.clone(),
        })
    }
}

impl Drop for ToolSession {
    fn drop(&mut self) {
        self.hub.close_session(&self.token);
    }
}

fn offered_name(kind: IntegrationKind, tool: &str) -> String {
    format!("{}_{tool}", kind.tool_prefix())
}

/// Primeiro texto do resultado (o motivo de uma falha, para a interface).
fn first_text(content: &Value) -> String {
    content.as_array().into_iter().flatten().find_map(|block| block["text"].as_str()).unwrap_or_default().chars().take(500).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use serde_json::json;

    use super::*;

    struct FakeCredentials(Vec<IntegrationKind>);
    impl IntegrationCredentials for FakeCredentials {
        fn access(&self, kind: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
            Ok(self.0.contains(&kind).then(|| IntegrationAccess { base_url: "https://servico".into(), token: "t".into() }))
        }
    }

    /// Guarda o que foi à tela, à parte o que foi gravado no histórico e, por último, as mudanças na configuração.
    #[derive(Default)]
    struct Recorder(Mutex<Vec<ToolActivity>>, Mutex<Vec<ToolActivity>>, Mutex<Vec<crate::application::events::ConfigurationArea>>);
    impl EventPublisher for Recorder {
        fn publish(&self, event: CoreEvent) {
            match event {
                CoreEvent::ToolActivity(activity) => self.0.lock().unwrap().push(activity),
                CoreEvent::ConfigurationChanged(area) => self.2.lock().unwrap().push(area),
                _ => {}
            }
        }
    }
    impl ToolCallLog for Recorder {
        fn record(&self, activity: &ToolActivity) -> Result<(), String> {
            self.1.lock().unwrap().push(activity.clone());
            Ok(())
        }
    }

    impl Recorder {
        fn statuses(&self) -> Vec<ToolCallStatus> {
            self.0.lock().unwrap().iter().map(|a| a.status).collect()
        }
    }

    /// YouTrack de mentira: uma consulta e uma escrita; conta as chamadas que chegaram ao serviço.
    #[derive(Default)]
    struct FakeYoutrack {
        calls: AtomicUsize,
        lists: AtomicUsize,
    }

    #[async_trait]
    impl ToolSource for FakeYoutrack {
        fn kind(&self) -> IntegrationKind {
            IntegrationKind::Youtrack
        }

        async fn list_tools(&self, _: &IntegrationAccess) -> Result<Vec<ToolDefinition>, String> {
            self.lists.fetch_add(1, Ordering::SeqCst);
            let tool = |name: &str, access| ToolDefinition { name: name.into(), description: String::new(), summary: None, input_schema: json!({}), access };
            Ok(vec![tool("get_issue", ToolAccess::Read), tool("add_issue_comment", ToolAccess::Write)])
        }

        async fn call_tool(&self, _: &IntegrationAccess, name: &str, _: Value) -> Result<ToolOutput, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(ToolOutput::text(format!("ok {name}")))
        }
    }

    fn hub(connected: Vec<IntegrationKind>) -> (Arc<ToolHub>, Arc<FakeYoutrack>, Arc<Recorder>) {
        let source = Arc::new(FakeYoutrack::default());
        let events = Arc::new(Recorder::default());
        let hub = Arc::new(ToolHub::new(vec![source.clone()], Arc::new(FakeCredentials(connected)), events.clone()).with_call_log(events.clone()));
        hub.serve_at(ToolServerAddress {
            mcp_url: "http://127.0.0.1:1/mcp".into(),
            hook_url: "http://127.0.0.1:1/hook".into(),
            english_hook_url: "http://127.0.0.1:1/hook/en".into(),
        });
        (hub, source, events)
    }

    fn context(mode: PermissionMode) -> ToolSessionContext {
        ToolSessionContext {
            conversation_id: "c".into(),
            message_id: "m".into(),
            permission_mode: mode,
            publishing_approval: PublishingApproval::Always,
            offers_app_tools: false,
            publisher_chat: false,
            allows_sending_out: true,
        }
    }

    #[tokio::test]
    async fn offers_the_tools_with_the_integration_prefix_and_lists_once() {
        let (hub, source, _) = hub(vec![IntegrationKind::Youtrack]);
        let session = hub.open_session(context(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;
        let names: Vec<String> = hub.list_tools(&token).await.unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["youtrack_get_issue", "youtrack_add_issue_comment"]);
        hub.list_tools(&token).await.unwrap();
        assert_eq!(source.lists.load(Ordering::SeqCst), 1, "a lista fica guardada");

        drop(session);
        assert_eq!(hub.list_tools(&token).await, Err(ToolHubError::UnknownSession), "o token morre com a resposta");
    }

    #[tokio::test]
    async fn custom_server_tools_run_reads_and_follow_the_mode_like_commands() {
        use crate::application::mcp_server_service::tests::{notes_draft, service};
        let (servers, _, connector, _) = service();
        servers.save(notes_draft()).await.unwrap();
        let events = Arc::new(Recorder::default());
        let hub = Arc::new(
            ToolHub::new(Vec::new(), Arc::new(FakeCredentials(Vec::new())), events.clone())
                .with_custom_servers(servers.clone())
                .with_call_log(events.clone()),
        );
        hub.serve_at(ToolServerAddress {
            mcp_url: "http://127.0.0.1:1/mcp".into(),
            hook_url: "http://127.0.0.1:1/hook".into(),
            english_hook_url: "http://127.0.0.1:1/hook/en".into(),
        });

        let ask = hub.open_session(context(PermissionMode::Ask));
        let token = ask.endpoint().unwrap().token;
        let offered: Vec<(String, ToolAccess)> =
            hub.list_tools(&token).await.unwrap().into_iter().map(|t| (t.name, t.definition.access)).collect();
        assert_eq!(offered, [("notas_ler_nota".to_string(), ToolAccess::Read), ("notas_gravar_nota".to_string(), ToolAccess::Command)]);

        let read = hub.call_tool(&token, "notas_ler_nota", json!({ "id": 1 })).await.unwrap();
        assert_eq!(read, ToolOutput::text("ler_nota ok"));
        let done = events.0.lock().unwrap().last().cloned().unwrap();
        assert_eq!((done.family, done.source.as_deref(), done.tool.as_str()), (ToolFamily::Mcp, Some("Notas"), "ler_nota"));
        assert_eq!(done.status, ToolCallStatus::Done);
        assert_eq!(events.1.lock().unwrap().last().unwrap().source.as_deref(), Some("Notas"), "o servidor vai ao histórico");

        // A ação espera a aprovação no chat; negada, o servidor nem é chamado.
        let pending = {
            let hub = hub.clone();
            let token = token.clone();
            tokio::spawn(async move { hub.call_tool(&token, "notas_gravar_nota", json!({ "texto": "x" })).await })
        };
        while events.statuses().last() != Some(&ToolCallStatus::AwaitingApproval) {
            tokio::task::yield_now().await;
        }
        let call_id = events.0.lock().unwrap().last().unwrap().call_id.clone();
        assert!(hub.resolve_approval(&call_id, false));
        assert!(pending.await.unwrap().unwrap().is_error);
        assert_eq!(connector.calls.lock().unwrap().len(), 1, "só a leitura chegou ao servidor");

        let bypass = hub.open_session(context(PermissionMode::BypassPermissions));
        let written = hub.call_tool(&bypass.endpoint().unwrap().token, "notas_gravar_nota", json!({})).await.unwrap();
        assert_eq!(written, ToolOutput::text("gravar_nota ok"), "ignorando permissões a ação roda direto");
        let plan = hub.open_session(context(PermissionMode::Plan));
        assert!(hub.call_tool(&plan.endpoint().unwrap().token, "notas_gravar_nota", json!({})).await.unwrap().is_error);
        let unknown = hub.call_tool(&token, "outro_gravar", json!({})).await.unwrap();
        assert!(unknown.is_error);
    }

    #[tokio::test]
    async fn reads_run_without_asking() {
        let (hub, source, events) = hub(vec![IntegrationKind::Youtrack]);
        let session = hub.open_session(context(PermissionMode::Ask));
        let output = hub.call_tool(&session.endpoint().unwrap().token, "youtrack_get_issue", json!({})).await.unwrap();
        assert_eq!(output, ToolOutput::text("ok get_issue"));
        assert_eq!(source.calls.load(Ordering::SeqCst), 1);
        assert_eq!(events.statuses(), [ToolCallStatus::Running, ToolCallStatus::Done]);
    }

    #[tokio::test]
    async fn plan_mode_refuses_writes_without_calling_the_service() {
        let (hub, source, events) = hub(vec![IntegrationKind::Youtrack]);
        let session = hub.open_session(context(PermissionMode::Plan));
        let output = hub.call_tool(&session.endpoint().unwrap().token, "youtrack_add_issue_comment", json!({})).await.unwrap();
        assert!(output.is_error);
        assert_eq!(source.calls.load(Ordering::SeqCst), 0);
        assert_eq!(events.statuses(), [ToolCallStatus::Denied]);
    }

    #[tokio::test]
    async fn without_the_preference_ignoring_permissions_publishes_without_asking() {
        let (hub, source, events) = hub(vec![IntegrationKind::Youtrack]);
        let mut by_mode = context(PermissionMode::BypassPermissions);
        by_mode.publishing_approval = PublishingApproval::ByPermissionMode;
        let session = hub.open_session(by_mode);
        let output = hub.call_tool(&session.endpoint().unwrap().token, "youtrack_add_issue_comment", json!({})).await.unwrap();
        assert!(!output.is_error);
        assert_eq!(source.calls.load(Ordering::SeqCst), 1);
        assert_eq!(events.statuses(), [ToolCallStatus::Running, ToolCallStatus::Done]);
    }

    /// Central com as ferramentas do Orquestra (agentes de verdade, servidores MCP de mentira).
    fn hub_with_app_tools() -> (Arc<ToolHub>, Arc<crate::application::agent_service::AgentService>, Arc<Recorder>) {
        use crate::adapters::outbound::providers::all_providers;
        use crate::adapters::outbound::seed::default_agents;
        use crate::adapters::outbound::storage::memory::InMemoryAgentRepository;
        use crate::application::agent_service::AgentService;
        use crate::application::catalog_service::CatalogService;
        let catalog = Arc::new(CatalogService::new(all_providers(&std::env::temp_dir().join("orquestra-testes"), true)));
        let agents = Arc::new(AgentService::new(default_agents, catalog, Arc::new(InMemoryAgentRepository::default())));
        let (servers, ..) = crate::application::mcp_server_service::tests::service();
        let events = Arc::new(Recorder::default());
        let app_tools = Arc::new(AppTools::new(agents.clone(), servers, events.clone()));
        let hub = Arc::new(ToolHub::new(Vec::new(), Arc::new(FakeCredentials(Vec::new())), events.clone()).with_app_tools(app_tools));
        hub.serve_at(ToolServerAddress {
            mcp_url: "http://127.0.0.1:1/mcp".into(),
            hook_url: "http://127.0.0.1:1/hook".into(),
            english_hook_url: "http://127.0.0.1:1/hook/en".into(),
        });
        (hub, agents, events)
    }

    fn free_chat(mode: PermissionMode) -> ToolSessionContext {
        ToolSessionContext { offers_app_tools: true, publishing_approval: PublishingApproval::ByPermissionMode, ..context(mode) }
    }

    #[tokio::test]
    async fn only_the_free_chat_gets_the_orquestra_tools() {
        let (hub, _, _) = hub_with_app_tools();
        let queue_session = hub.open_session(context(PermissionMode::BypassPermissions));
        let token = queue_session.endpoint().unwrap().token;
        assert!(hub.list_tools(&token).await.unwrap().is_empty());
        let output = hub.call_tool(&token, "orquestra_list_agents", json!({})).await.unwrap();
        assert!(output.is_error, "uma fila não chama as ferramentas do Orquestra");

        let free_session = hub.open_session(free_chat(PermissionMode::Ask));
        let token = free_session.endpoint().unwrap().token;
        let names: Vec<String> = hub.list_tools(&token).await.unwrap().into_iter().map(|t| t.name).collect();
        let expected = ["list_agents", "list_queues", "create_agent", "create_queue", "add_mcp_server"].map(|tool| format!("orquestra_{tool}"));
        assert_eq!(names, expected);
        let output = hub.call_tool(&token, "orquestra_list_agents", json!({})).await.unwrap();
        assert!(!output.is_error && first_text(&output.content).contains("\"id\": \"planner\""), "consultar não pede aprovação");
    }

    #[tokio::test]
    async fn creating_follows_the_permission_mode() {
        let (hub, agents, events) = hub_with_app_tools();
        let session = hub.open_session(free_chat(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;
        let arguments = json!({
            "name": "Revisor de layout",
            "description": "Confere o layout",
            "instructions": "Compare com o design.",
            "phase": "validation"
        });
        let call = tokio::spawn({
            let (hub, token, arguments) = (hub.clone(), token.clone(), arguments.clone());
            async move { hub.call_tool(&token, "orquestra_create_agent", arguments).await.unwrap() }
        });
        let activity = loop {
            if let Some(activity) = events.0.lock().unwrap().first().cloned() {
                break activity;
            }
            tokio::task::yield_now().await;
        };
        assert_eq!(activity.status, ToolCallStatus::AwaitingApproval, "perguntar sempre pede aprovação");
        assert_eq!((activity.family, activity.tool.as_str()), (ToolFamily::Orquestra, "create_agent"));
        let preview = activity.preview.expect("o cartão mostra o agente");
        assert_eq!(preview.summary, "Revisor de layout");
        let content = preview.content.unwrap();
        assert!(content.contains("Compare com o design."), "as instruções completas vão ao cartão");
        assert!(content.contains("Fase: Validação"), "o cartão mostra a fase escolhida: {content}");
        assert!(agents.list().iter().all(|a| a.name != "Revisor de layout"), "nada é criado antes da aprovação");

        assert!(hub.resolve_approval(&activity.call_id, true));
        let output = call.await.unwrap();
        assert!(!output.is_error && first_text(&output.content).contains("custom-"), "devolve o id: {output:?}");
        let created = agents.list().into_iter().find(|a| a.name == "Revisor de layout").expect("criado");
        assert_eq!((created.appearance.glyph.as_str(), created.appearance.color.as_str()), ("bolt", "#1B7C83"), "aparência padrão");
        assert_eq!((created.phase, created.stage), (crate::domain::agent::AgentPhase::Validation, Some(3)), "a fase confere a ordem");
        assert_eq!(*events.2.lock().unwrap(), [crate::application::events::ConfigurationArea::Agents], "a interface relê os agentes");

        let plan = hub.open_session(free_chat(PermissionMode::Plan));
        let output = hub.call_tool(&plan.endpoint().unwrap().token, "orquestra_create_agent", arguments).await.unwrap();
        assert!(output.is_error, "só planejar recusa");
        assert_eq!(agents.list().iter().filter(|a| a.name == "Revisor de layout").count(), 1);

        events.0.lock().unwrap().clear();
        let bypass = hub.open_session(free_chat(PermissionMode::BypassPermissions));
        let queue = json!({ "name": "Layout", "agentIds": ["planner", "developer", created.id] });
        let output = hub.call_tool(&bypass.endpoint().unwrap().token, "orquestra_create_queue", queue).await.unwrap();
        assert!(!output.is_error, "ignorar permissões cria direto: {output:?}");
        assert_eq!(events.statuses(), [ToolCallStatus::Running, ToolCallStatus::Done]);
        assert!(agents.list_queues().iter().any(|q| q.name == "Layout"));
    }

    #[tokio::test]
    async fn the_queue_the_user_adjusted_in_the_editor_is_the_one_created() {
        use crate::domain::queue::{RecoveryMode, ResultApproval};
        let (hub, agents, events) = hub_with_app_tools();
        let session = hub.open_session(free_chat(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;
        let proposed = json!({ "name": "Rápida", "agentIds": ["planner", "developer", "tester"], "stepPolicies": { "developer": "always" } });
        let call = tokio::spawn({
            let (hub, token) = (hub.clone(), token.clone());
            async move { hub.call_tool(&token, "orquestra_create_queue", proposed).await.unwrap() }
        });
        let activity = loop {
            if let Some(activity) = events.0.lock().unwrap().first().cloned() {
                break activity;
            }
            tokio::task::yield_now().await;
        };
        let preview = activity.preview.unwrap().content.unwrap();
        assert!(preview.contains("2. Desenvolvedor (aprovação do resultado: sempre)"), "{preview}");
        assert!(preview.ends_with("Quando der errado: o Orquestrador resolve (vezes seguidas sem chamar você: até 3)"), "{preview}");

        // Ajuste inválido (regra para o Planejador): recusado, e a chamada continua esperando o usuário corrigir.
        let invalid = json!({ "name": "Rápida", "agentIds": ["planner", "developer"], "stepPolicies": { "planner": "always" } });
        assert!(hub.approve_with_arguments(&activity.call_id, invalid).is_err());
        let edited = json!({
            "name": "Rápida",
            "agentIds": ["planner", "developer", "tester"],
            "stepPolicies": { "tester": "whenInDoubt" },
            "recovery": "askFirst",
            "maxUnattendedReturns": 5
        });
        assert_eq!(hub.approve_with_arguments(&activity.call_id, edited.clone()), Ok(true));
        let output = call.await.unwrap();
        assert!(!output.is_error && first_text(&output.content).contains("3. Testador (aprovação do resultado: só com dúvidas)"), "{output:?}");
        let queue = agents.list_queues().into_iter().find(|q| q.name == "Rápida").expect("criada");
        assert_eq!(queue.flow.step_policies, [("tester".to_string(), ResultApproval::WhenInDoubt)].into());
        assert_eq!((queue.flow.recovery, queue.flow.max_unattended_returns), (RecoveryMode::AskFirst, 5));
        assert!(first_text(&output.content).contains("Quando der errado: perguntar antes de continuar"), "{output:?}");
        assert_eq!(events.0.lock().unwrap().last().map(|a| a.arguments.clone()), Some(edited), "o histórico mostra o que o usuário aprovou");
        assert_eq!(hub.approve_with_arguments(&activity.call_id, json!({})), Ok(false), "cada aprovação vale uma vez");
    }

    #[tokio::test]
    async fn only_the_queue_creation_accepts_adjusted_arguments() {
        let (hub, _, events) = hub_with_app_tools();
        let session = hub.open_session(free_chat(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;
        let call = tokio::spawn({
            let (hub, token) = (hub.clone(), token.clone());
            async move { hub.call_tool(&token, "orquestra_create_agent", json!({ "name": "Doc", "instructions": "Documenta." })).await.unwrap() }
        });
        let call_id = loop {
            if let Some(activity) = events.0.lock().unwrap().first() {
                break activity.call_id.clone();
            }
            tokio::task::yield_now().await;
        };
        assert!(hub.approve_with_arguments(&call_id, json!({ "name": "Outro", "instructions": "x" })).is_err());
        assert!(hub.resolve_approval(&call_id, false), "continua esperando a resposta");
        assert!(call.await.unwrap().is_error);
    }

    #[tokio::test]
    async fn an_invalid_request_is_refused_before_the_approval() {
        let (hub, _, events) = hub_with_app_tools();
        let session = hub.open_session(free_chat(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;
        let backwards = json!({ "name": "Ao contrário", "agentIds": ["developer", "planner"] });
        let output = hub.call_tool(&token, "orquestra_create_queue", backwards).await.unwrap();
        assert!(output.is_error && first_text(&output.content).contains("precisa vir antes"), "{output:?}");
        let output = hub.call_tool(&token, "orquestra_create_agent", json!({ "name": "Sem instruções" })).await.unwrap();
        assert!(output.is_error, "argumento obrigatório faltando");
        assert!(events.0.lock().unwrap().is_empty(), "nenhum cartão de aprovação para o que não pode ser criado");
    }

    #[tokio::test]
    async fn creating_a_repository_is_exclusive_to_publisher_chat_and_always_asks() {
        use crate::adapters::outbound::tools::github::GithubTools;
        let events = Arc::new(Recorder::default());
        let hub = Arc::new(ToolHub::new(vec![Arc::new(GithubTools::new())], Arc::new(FakeCredentials(vec![IntegrationKind::Github])), events.clone()));
        hub.serve_at(ToolServerAddress {
            mcp_url: "http://127.0.0.1:1/mcp".into(),
            hook_url: "http://127.0.0.1:1/hook".into(),
            english_hook_url: "http://127.0.0.1:1/hook/en".into(),
        });
        let tool = "github_create_repository";
        let normal = hub.open_session(context(PermissionMode::BypassPermissions));
        let token = normal.endpoint().unwrap().token;
        assert!(!hub.list_tools(&token).await.unwrap().iter().any(|t| t.name == tool));
        assert!(hub.call_tool(&token, tool, json!({})).await.unwrap().is_error);
        let session = hub.open_session(ToolSessionContext {
            publisher_chat: true, allows_sending_out: false, publishing_approval: PublishingApproval::ByPermissionMode,
            ..context(PermissionMode::BypassPermissions)
        });
        let token = session.endpoint().unwrap().token;
        assert!(hub.list_tools(&token).await.unwrap().iter().any(|t| t.name == tool));
        let call = tokio::spawn({
            let hub = hub.clone();
            async move { hub.call_tool(&token, tool, json!({"name":"exemplo"})).await.unwrap() }
        });
        let id = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                if let Some(activity) = events.0.lock().unwrap().first() { break activity.call_id.clone(); }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        assert_eq!(events.statuses(), [ToolCallStatus::AwaitingApproval]);
        assert!(hub.resolve_approval(&id, false));
        assert!(call.await.unwrap().is_error);
    }

    #[tokio::test]
    async fn writes_wait_for_the_approval_in_the_chat() {
        let (hub, source, events) = hub(vec![IntegrationKind::Youtrack]);
        let session = hub.open_session(context(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;

        let call = tokio::spawn({
            let (hub, token) = (hub.clone(), token.clone());
            async move { hub.call_tool(&token, "youtrack_add_issue_comment", json!({ "text": "oi" })).await.unwrap() }
        });
        let call_id = loop {
            if let Some(activity) = events.0.lock().unwrap().first() {
                break activity.call_id.clone();
            }
            tokio::task::yield_now().await;
        };
        assert_eq!(events.0.lock().unwrap()[0].arguments, json!({ "text": "oi" }), "o usuário vê o que vai acontecer");
        assert_eq!(source.calls.load(Ordering::SeqCst), 0, "nada acontece antes da aprovação");
        assert!(hub.resolve_approval(&call_id, true));
        assert!(!hub.resolve_approval(&call_id, true), "cada aprovação vale uma vez");

        assert!(!call.await.unwrap().is_error);
        assert_eq!(source.calls.load(Ordering::SeqCst), 1);
        assert_eq!(events.statuses(), [ToolCallStatus::AwaitingApproval, ToolCallStatus::Running, ToolCallStatus::Done]);
        assert_eq!(*events.1.lock().unwrap(), *events.0.lock().unwrap(), "cada passo mostrado na tela fica no histórico");
    }

    #[tokio::test]
    async fn a_denial_or_the_end_of_the_reply_refuses_the_write() {
        let (hub, source, events) = hub(vec![IntegrationKind::Youtrack]);
        // Publicar pede aprovação até ao ignorar permissões.
        for (deny_by_user, mode) in [(true, PermissionMode::AcceptEdits), (false, PermissionMode::BypassPermissions)] {
            events.0.lock().unwrap().clear();
            let session = hub.open_session(context(mode));
            let token = session.endpoint().unwrap().token;
            let call = tokio::spawn({
                let (hub, token) = (hub.clone(), token.clone());
                async move { hub.call_tool(&token, "youtrack_add_issue_comment", json!({})).await.unwrap() }
            });
            let call_id = loop {
                if let Some(activity) = events.0.lock().unwrap().first() {
                    break activity.call_id.clone();
                }
                tokio::task::yield_now().await;
            };
            if deny_by_user { hub.resolve_approval(&call_id, false); } else { drop(session); }
            let output = call.await.unwrap();
            assert_eq!(output, ToolOutput::error(if deny_by_user { USER_REFUSAL_PT_BR } else { CLOSED_REFUSAL_PT_BR }));
            assert_eq!(events.statuses(), [ToolCallStatus::AwaitingApproval, ToolCallStatus::Denied]);
        }
        assert_eq!(source.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn unknown_or_disconnected_tools_fail_softly() {
        let (hub, source, _) = hub(vec![IntegrationKind::Youtrack]);
        let session = hub.open_session(context(PermissionMode::BypassPermissions));
        let token = session.endpoint().unwrap().token;
        assert!(!hub.call_tool(&token, "youtrack_get_issue", json!({})).await.unwrap().is_error);
        assert!(hub.call_tool(&token, "youtrack_apagar_tudo", json!({})).await.unwrap().is_error);
        assert!(hub.call_tool(&token, "outra_coisa", json!({})).await.unwrap().is_error);
        assert_eq!(source.calls.load(Ordering::SeqCst), 1);

        let (offline, _, _) = super::tests::hub(Vec::new());
        let session = offline.open_session(context(PermissionMode::BypassPermissions));
        let token = session.endpoint().unwrap().token;
        assert!(offline.list_tools(&token).await.unwrap().is_empty());
        assert!(offline.call_tool(&token, "youtrack_get_issue", json!({})).await.unwrap().is_error);
        let catalog = offline.catalog().await;
        assert_eq!((catalog.len(), catalog[0].connected), (1, false));
    }

    #[test]
    fn without_the_local_server_replies_have_no_tools() {
        let hub = Arc::new(ToolHub::new(Vec::new(), Arc::new(FakeCredentials(Vec::new())), Arc::new(Recorder::default())));
        assert!(hub.open_session(context(PermissionMode::Ask)).endpoint().is_none());
    }

    fn cli_call(id: &str, access: ToolAccess) -> CliToolCall {
        let preview = ToolPreview { summary: "npm test".into(), content: Some("npm test".into()), format: crate::domain::tools::PreviewFormat::Command };
        CliToolCall { id: id.into(), tool: "Bash".into(), family: ToolFamily::Terminal, access, arguments: json!({}), preview }
    }

    #[tokio::test]
    async fn cli_tools_follow_the_mode_and_finish_with_the_hook() {
        let (hub, _, events) = hub(Vec::new());
        let session = hub.open_session(context(PermissionMode::BypassPermissions));
        let token = session.endpoint().unwrap().token;
        assert_eq!(hub.review_cli_call(&token, cli_call("a", ToolAccess::Command)).await, Ok(CliVerdict::Allow));
        assert_eq!(hub.review_cli_call(&token, cli_call("b", ToolAccess::Read)).await, Ok(CliVerdict::Allow));
        hub.finish_cli_call(&token, "a", Some("Exit code: 1".into()));
        hub.finish_cli_call(&token, "a", None);
        assert_eq!(events.statuses(), [ToolCallStatus::Running, ToolCallStatus::Running, ToolCallStatus::Failed], "o fim vale uma vez");
        drop(session);
        assert_eq!(events.statuses().last(), Some(&ToolCallStatus::Done), "a que ficou rodando termina com a resposta");

        let plan = hub.open_session(context(PermissionMode::Plan));
        let verdict = hub.review_cli_call(&plan.endpoint().unwrap().token, cli_call("c", ToolAccess::Edit)).await;
        assert_eq!(verdict, Ok(CliVerdict::Refuse(PLAN_MODE_REFUSAL_PT_BR)));
    }

    #[tokio::test]
    async fn a_scoped_request_never_commits_pushes_or_writes_to_a_service_even_bypassing_permissions() {
        let (hub, source, events) = hub(vec![IntegrationKind::Youtrack]);
        let scoped = hub.open_session(ToolSessionContext { allows_sending_out: false, ..context(PermissionMode::BypassPermissions) });
        let token = scoped.endpoint().unwrap().token;
        let bash = |id: &str, command: &str| {
            let (family, access) = crate::domain::tools::classify_command(command);
            let preview = ToolPreview { summary: command.into(), content: None, format: crate::domain::tools::PreviewFormat::Command };
            CliToolCall { id: id.into(), tool: "Bash".into(), family, access, arguments: json!({ "command": command }), preview }
        };
        let refused = Ok(CliVerdict::Refuse(scoped_request_refusal()));
        assert_eq!(hub.review_cli_call(&token, bash("a", "git commit -am x")).await, refused);
        assert_eq!(hub.review_cli_call(&token, bash("b", "git push")).await, refused);
        assert_eq!(events.statuses().last(), Some(&ToolCallStatus::Denied));
        assert_eq!(hub.review_cli_call(&token, bash("c", "npm test")).await, Ok(CliVerdict::Allow), "o resto segue o modo");
        assert_eq!(hub.review_cli_call(&token, bash("d", "git add .")).await, Ok(CliVerdict::Allow));
        let comment = hub.call_tool(&token, "youtrack_add_issue_comment", json!({})).await.unwrap();
        assert!(comment.is_error);
        assert_eq!(source.calls.load(Ordering::SeqCst), 0, "o comentário nem chega ao serviço");

        let whole_queue = hub.open_session(context(PermissionMode::BypassPermissions));
        let verdict = hub.review_cli_call(&whole_queue.endpoint().unwrap().token, bash("e", "git push")).await;
        assert_eq!(verdict, Ok(CliVerdict::Allow), "sem escopo, o modo decide");
    }

    #[tokio::test]
    async fn an_approval_without_answer_expires_as_a_refusal() {
        let (hub, _, events) = hub(Vec::new());
        let session = hub.open_session(context(PermissionMode::Ask));
        let token = session.endpoint().unwrap().token;
        let activity = ToolActivity {
            conversation_id: "c".into(),
            message_id: "m".into(),
            call_id: "x".into(),
            family: ToolFamily::Terminal,
            source: None,
            tool: "Bash".into(),
            access: ToolAccess::Command,
            status: ToolCallStatus::Running,
            arguments: json!({}),
            preview: None,
            detail: None,
        };
        let answer = hub.ask_approval_within(&token, &activity, Duration::from_millis(20)).await;
        assert!(matches!(answer, ApprovalAnswer::Expired));
        assert_eq!(events.statuses(), [ToolCallStatus::AwaitingApproval, ToolCallStatus::Denied]);
        assert!(!hub.resolve_approval("x", true), "a aprovação vencida não espera mais");
    }

    #[tokio::test]
    async fn refusals_and_the_hook_address_follow_the_language() {
        use crate::domain::locale::with_locale;
        let (hub, _, _) = hub(Vec::new());
        let session = hub.open_session(context(PermissionMode::Plan));
        assert_eq!(session.endpoint().unwrap().hook_url, "http://127.0.0.1:1/hook");
        assert_eq!(with_locale(Locale::En, || session.endpoint().unwrap().hook_url), "http://127.0.0.1:1/hook/en");
        assert!(with_locale(Locale::En, plan_mode_refusal).starts_with("Refused: the conversation is in plan mode"));
        assert!(with_locale(Locale::En, user_refusal).starts_with("The user denied this action."));
        assert_eq!(with_locale(Locale::En, || unknown_tool("x_y")), ToolOutput::error("The tool 'x_y' does not exist."));
    }
}
