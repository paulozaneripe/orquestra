//! Ferramentas do próprio Orquestra, oferecidas só no chat livre: o LLM consulta e cria agentes, filas de orquestração e
//! servidores MCP a pedido do usuário. Tudo passa pelas mesmas validações das telas, antes de pedir a aprovação (o
//! usuário só aprova o que pode ser criado). Criar segue o modo de permissão da conversa, como as demais ações, com o que
//! vai ser criado no cartão de aprovação.
use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::application::agent_service::AgentService;
use crate::application::error::AppError;
use crate::application::events::{ConfigurationArea, CoreEvent};
use crate::application::mcp_server_service::{McpServerService, McpServerStatus, McpServerView};
use crate::application::ports::{EventPublisher, ToolDefinition, ToolOutput};
use crate::domain::agent::{AgentAppearance, AgentDraft, AgentPhase, AgentProfile, ModelSource};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::mcp_server::{McpServerDraft, McpTransport, McpTransportDraft, SecretEntry};
use crate::domain::queue::{
    OrchestrationQueue, PlanApproval, PublicationMode, QueueDraft, QueueFlow, RecoveryMode, ResultApproval, DEFAULT_UNATTENDED_RETURNS,
    UNATTENDED_RETURNS_RANGE,
};
use crate::domain::tools::{PreviewFormat, ToolAccess, ToolPreview};

/// Começo do nome das ferramentas (`orquestra_create_queue`); servidores personalizados não podem usá-lo.
pub const TOOL_PREFIX: &str = "orquestra";

/// Símbolos e cores do selo que o LLM pode escolher: os mesmos de `desktop/src/config/agentAppearance.ts` (chaves
/// persistidas; um símbolo novo entra nos dois lugares).
const AGENT_GLYPHS: [&str; 24] = [
    "message", "check", "code", "search", "chart-bar", "test-pipe", "bug", "terminal", "git-merge", "database", "shield-check", "lock",
    "list-check", "calendar", "file-text", "book", "pencil", "language", "brush", "bulb", "users", "cloud", "rocket", "bolt",
];
const AGENT_COLORS: [&str; 12] =
    ["#2F81F7", "#0969DA", "#1B7C83", "#1A7F37", "#BF8700", "#FC6D26", "#D97757", "#CF222E", "#BF3989", "#8250DF", "#3F3F46", "#6E7781"];
/// Aparência de um agente novo quando o LLM não escolhe (a mesma do editor).
const DEFAULT_GLYPH: &str = "bolt";
const DEFAULT_COLOR: &str = "#1B7C83";

/// Ferramentas oferecidas. O nome é o que o LLM chama, sem o prefixo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTool {
    ListAgents,
    ListQueues,
    CreateAgent,
    CreateQueue,
    AddMcpServer,
}

impl AppTool {
    const ALL: [AppTool; 5] = [AppTool::ListAgents, AppTool::ListQueues, AppTool::CreateAgent, AppTool::CreateQueue, AppTool::AddMcpServer];

    pub fn name(self) -> &'static str {
        match self {
            AppTool::ListAgents => "list_agents",
            AppTool::ListQueues => "list_queues",
            AppTool::CreateAgent => "create_agent",
            AppTool::CreateQueue => "create_queue",
            AppTool::AddMcpServer => "add_mcp_server",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// Consultar é leitura e roda direto; criar mexe na configuração do app e segue o modo de permissão.
    pub fn access(self) -> ToolAccess {
        match self {
            AppTool::ListAgents | AppTool::ListQueues => ToolAccess::Read,
            AppTool::CreateAgent | AppTool::CreateQueue | AppTool::AddMcpServer => ToolAccess::Write,
        }
    }

    /// O usuário pode ajustar os argumentos antes de aprovar (a fila, revisada no editor).
    pub fn accepts_edited_arguments(self) -> bool {
        self == AppTool::CreateQueue
    }

    fn description(self) -> &'static str {
        match self {
            AppTool::ListAgents => tr(
                "Lista os agentes do Orquestra (padrão e personalizados) com id, papel e descrição. Consulte antes de criar \
                 agentes ou filas, para reaproveitar os que já existem.",
                "Lists Orquestra's agents (default and custom) with id, role and description. Check it before creating agents \
                 or queues, to reuse the ones that already exist.",
            ),
            AppTool::ListQueues => tr(
                "Lista as filas de orquestração com os agentes na ordem, a aprovação do plano, a publicação e a aprovação do \
                 resultado de cada agente.",
                "Lists the orchestration queues with their agents in order, the plan approval, the publication and the result \
                 approval of each agent.",
            ),
            AppTool::CreateAgent => tr(
                "Cria um agente personalizado, que pode entrar em filas de orquestração. As instruções são o prompt de sistema \
                 do agente: escreva o papel, o que ele faz e o que entrega. Ele usa o LLM global dos agentes (o usuário troca \
                 depois em Configurações > Agentes). Conforme o modo de permissão, o usuário aprova antes; devolve o id para usar em create_queue.",
                "Creates a custom agent, which can join orchestration queues. The instructions are the agent's system prompt: \
                 write its role, what it does and what it delivers. It uses the agents' global LLM (the user can change it later \
                 in Settings > Agents). Depending on the permission mode, the user approves first; returns the id to use in create_queue.",
            ),
            AppTool::CreateQueue => tr(
                "Cria uma fila de orquestração com agentes existentes (ids de list_agents ou de create_agent), na ordem em que \
                 atuam. Regras: Planejador antes do Desenvolvedor, e os dois antes do Testador e do Revisor; agentes \
                 personalizados entram em qualquer posição; o Assistente não entra em filas. Em stepPolicies, diga quais agentes \
                 param a fila para o usuário aprovar o resultado (o Planejador e o Publicador não: as paradas deles são o plano \
                 e a publicação). Em recovery, o que a fila faz quando um agente reprova ou bloqueia. Conforme o modo de \
                 permissão, o usuário aprova antes e pode ajustar a fila no editor; a resposta traz a fila como foi criada.",
                "Creates an orchestration queue with existing agents (ids from list_agents or create_agent), in the order they \
                 act. Rules: Planner before Developer, and both before Tester and Reviewer; custom agents go in any position; \
                 the Assistant does not join queues. In stepPolicies, say which agents stop the queue for the user to approve \
                 their result (not the Planner nor the Publisher: their stops are the plan and publishing). In recovery, what the \
                 queue does when an agent rejects or is blocked. Depending on the permission mode, the user approves first and \
                 may adjust the queue in the editor; the reply brings the queue as it was created.",
            ),
            AppTool::AddMcpServer => tr(
                "Cadastra um servidor MCP no Orquestra (aparece em Integrações MCP e as ferramentas dele vão a todos os \
                 agentes). Local (stdio): o comando e os argumentos, como \"npx\" e [\"-y\", \"pacote\"]. Remoto (http): a URL. \
                 Nunca informe valores de tokens ou senhas: diga só os nomes das variáveis (stdio) ou cabeçalhos (http) que o \
                 servidor precisa; o servidor entra desligado e o usuário preenche os valores na tela. Conforme o modo de permissão, o \
                 usuário aprova antes.",
                "Registers an MCP server in Orquestra (it shows in MCP integrations and its tools go to every agent). Local \
                 (stdio): the command and arguments, like \"npx\" and [\"-y\", \"package\"]. Remote (http): the URL. Never pass \
                 token or password values: give only the names of the variables (stdio) or headers (http) the server needs; the \
                 server starts disabled and the user fills in the values on screen. Depending on the permission mode, the user approves \
                 first.",
            ),
        }
    }

    fn input_schema(self) -> Value {
        match self {
            AppTool::ListAgents | AppTool::ListQueues => json!({ "type": "object", "properties": {} }),
            AppTool::CreateAgent => json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "description": { "type": "string", "description": tr("Uma frase sobre o agente.", "One sentence about the agent.") },
                    "instructions": { "type": "string" },
                    "glyph": { "type": "string", "enum": AGENT_GLYPHS },
                    "color": { "type": "string", "enum": AGENT_COLORS },
                    "phase": {
                        "type": "string",
                        "enum": ["free", "preparation", "development", "validation", "postDelivery"],
                        "description": tr(
                            "Fase do agente na fila, que só confere a posição dele: free (em qualquer lugar; o padrão), \
                             preparation (antes do Desenvolvedor), development (com o Desenvolvedor), validation (depois dele, com o \
                             Testador e o Revisor) ou postDelivery (depois do Publicador).",
                            "The agent's phase in a queue, which only checks its position: free (anywhere; the default), \
                             preparation (before the Developer), development (with the Developer), validation (after it, with the \
                             Tester and the Reviewer) or postDelivery (after the Publisher).",
                        ),
                    },
                },
                "required": ["name", "instructions"],
            }),
            AppTool::CreateQueue => json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "agentIds": { "type": "array", "items": { "type": "string" } },
                    "planApproval": {
                        "type": "string",
                        "enum": ["always", "whenInDoubt", "never"],
                        "description": tr("Quando a fila para para o usuário aprovar o plano (padrão: always).",
                            "When the queue stops for the user to approve the plan (default: always)."),
                    },
                    "publication": {
                        "type": "string",
                        "enum": ["onClick", "automatic", "approveEachStep"],
                        "description": tr("Como a publicação (commit, push, MR) começa (padrão: onClick).",
                            "How publishing (commit, push, MR) starts (default: onClick)."),
                    },
                    "stepPolicies": {
                        "type": "object",
                        "additionalProperties": { "type": "string", "enum": ["never", "whenInDoubt", "always"] },
                        "description": tr(
                            "Aprovação do resultado por agente, pelo id: always (a fila para depois de cada resultado dele), \
                             whenInDoubt (para só quando ele tem dúvidas) ou never (segue direto; o padrão de quem não aparece).",
                            "Result approval per agent, by id: always (the queue stops after each of its results), whenInDoubt \
                             (stops only when it has doubts) or never (goes straight on; the default for anyone not listed).",
                        ),
                    },
                    "recovery": {
                        "type": "string",
                        "enum": ["orchestrator", "askFirst"],
                        "description": tr(
                            "Quando um agente reprova ou bloqueia: orchestrator (o Orquestrador lê o motivo e escolhe quem refaz; o \
                             padrão) ou askFirst (o Orquestrador sugere e o usuário decide).",
                            "When an agent rejects or is blocked: orchestrator (the Orchestrator reads the reason and picks who redoes \
                             the work; the default) or askFirst (the Orchestrator suggests and the user decides).",
                        ),
                    },
                    "maxUnattendedReturns": {
                        "type": "integer",
                        "minimum": UNATTENDED_RETURNS_RANGE.start(),
                        "maximum": UNATTENDED_RETURNS_RANGE.end(),
                        "description": tr(
                            "Com recovery orchestrator, quantas voltas seguidas (reprovações e bloqueios) a fila dá sem o usuário antes \
                             de parar e esperar a decisão dele (padrão: 3).",
                            "With recovery orchestrator, how many rounds in a row (rejections and blockers) the queue goes without the \
                             user before stopping to wait for their decision (default: 3).",
                        ),
                    },
                },
                "required": ["name", "agentIds"],
            }),
            AppTool::AddMcpServer => json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "transport": { "type": "string", "enum": ["stdio", "http"] },
                    "command": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "url": { "type": "string" },
                    "secretNames": { "type": "array", "items": { "type": "string" } },
                },
                "required": ["name", "transport"],
            }),
        }
    }
}

/// Chamada conferida e pronta para a aprovação: o que será feito e o resumo para o cartão.
#[derive(Debug, Clone)]
pub struct PreparedCall {
    action: Action,
    /// Para o cartão de aprovação; as consultas não têm.
    pub preview: Option<ToolPreview>,
}

#[derive(Debug, Clone)]
enum Action {
    ListAgents,
    ListQueues,
    CreateAgent(AgentDraft),
    CreateQueue(QueueDraft),
    /// `enabled` = não precisa de valores do usuário; senão entra desligado.
    AddMcpServer { draft: McpServerDraft, enabled: bool },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateAgentArgs {
    name: String,
    #[serde(default)]
    description: String,
    instructions: String,
    glyph: Option<String>,
    color: Option<String>,
    #[serde(default)]
    phase: AgentPhase,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateQueueArgs {
    name: String,
    agent_ids: Vec<String>,
    #[serde(default)]
    plan_approval: PlanApproval,
    #[serde(default)]
    publication: PublicationMode,
    #[serde(default)]
    step_policies: BTreeMap<String, ResultApproval>,
    #[serde(default)]
    recovery: RecoveryMode,
    max_unattended_returns: Option<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddMcpServerArgs {
    name: String,
    transport: String,
    #[serde(default)]
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    secret_names: Vec<String>,
}

pub struct AppTools {
    agents: Arc<AgentService>,
    mcp_servers: Arc<McpServerService>,
    events: Arc<dyn EventPublisher>,
}

impl AppTools {
    pub fn new(agents: Arc<AgentService>, mcp_servers: Arc<McpServerService>, events: Arc<dyn EventPublisher>) -> Self {
        Self { agents, mcp_servers, events }
    }

    /// Definições no idioma em uso, com o nome sem prefixo.
    pub fn definitions(&self) -> Vec<ToolDefinition> {
        AppTool::ALL
            .into_iter()
            .map(|tool| ToolDefinition {
                name: tool.name().to_string(),
                description: tool.description().to_string(),
                summary: None,
                input_schema: tool.input_schema(),
                access: tool.access(),
            })
            .collect()
    }

    /// Lê os argumentos e confere o que seria criado, sem gravar nada. `Err` = o motivo, para o LLM corrigir.
    pub fn prepare(&self, tool: AppTool, arguments: Value) -> Result<PreparedCall, String> {
        let invalid = |error: serde_json::Error| match locale() {
            Locale::PtBr => format!("Argumentos inválidos: {error}"),
            Locale::En => format!("Invalid arguments: {error}"),
        };
        match tool {
            AppTool::ListAgents => Ok(PreparedCall { action: Action::ListAgents, preview: None }),
            AppTool::ListQueues => Ok(PreparedCall { action: Action::ListQueues, preview: None }),
            AppTool::CreateAgent => {
                let args: CreateAgentArgs = serde_json::from_value(arguments).map_err(invalid)?;
                let draft = self.agents.validate_new_agent(agent_draft(args)).map_err(describe)?;
                let preview = text_preview(&draft.name, agent_details(&draft));
                Ok(PreparedCall { action: Action::CreateAgent(draft), preview: Some(preview) })
            }
            AppTool::CreateQueue => {
                let args: CreateQueueArgs = serde_json::from_value(arguments).map_err(invalid)?;
                let flow = QueueFlow {
                    plan_approval: args.plan_approval,
                    publication: args.publication,
                    step_policies: args.step_policies,
                    recovery: args.recovery,
                    max_unattended_returns: args.max_unattended_returns.unwrap_or(DEFAULT_UNATTENDED_RETURNS),
                };
                let draft = QueueDraft { name: args.name, agent_ids: args.agent_ids, flow };
                let draft = self.agents.validated_queue(draft).map_err(describe)?;
                let preview = text_preview(&draft.name, self.queue_details(&draft.agent_ids, &draft.flow));
                Ok(PreparedCall { action: Action::CreateQueue(draft), preview: Some(preview) })
            }
            AppTool::AddMcpServer => {
                let args: AddMcpServerArgs = serde_json::from_value(arguments).map_err(invalid)?;
                let enabled = args.secret_names.is_empty();
                let draft = mcp_server_draft(args)?;
                let server = self.mcp_servers.validate_new(draft.clone()).map_err(describe)?;
                let preview = text_preview(&server.name, mcp_server_details(&server.transport));
                Ok(PreparedCall { action: Action::AddMcpServer { draft, enabled }, preview: Some(preview) })
            }
        }
    }

    /// Executa a chamada já aprovada e avisa a interface do que mudou.
    pub async fn run(&self, call: PreparedCall) -> ToolOutput {
        match call.action {
            Action::ListAgents => json_output(&self.agents.list().iter().map(agent_summary).collect::<Vec<_>>()),
            Action::ListQueues => json_output(&self.agents.list_queues().iter().map(|q| self.queue_summary(q)).collect::<Vec<_>>()),
            Action::CreateAgent(draft) => match self.agents.create_agent(draft) {
                Err(error) => ToolOutput::error(describe(error)),
                Ok(agent) => {
                    self.changed(ConfigurationArea::Agents);
                    ToolOutput::text(match locale() {
                        Locale::PtBr => format!("Agente \"{}\" criado com o id {}.", agent.name, agent.id),
                        Locale::En => format!("Agent \"{}\" created with id {}.", agent.name, agent.id),
                    })
                }
            },
            Action::CreateQueue(draft) => match self.agents.create_queue_returning(draft) {
                Err(error) => ToolOutput::error(describe(error)),
                Ok(queue) => {
                    self.changed(ConfigurationArea::Queues);
                    // O usuário pode ter ajustado a fila no editor antes de aprovar: a resposta diz como ela ficou.
                    let details = self.queue_details(&queue.agent_ids, &queue.flow);
                    ToolOutput::text(match locale() {
                        Locale::PtBr => format!(
                            "Fila \"{}\" criada (id {}). Ela aparece na barra lateral: clicar nela abre um chat com a fila.\n\n{details}",
                            queue.name, queue.id
                        ),
                        Locale::En => format!(
                            "Queue \"{}\" created (id {}). It shows in the sidebar: clicking it opens a chat with the queue.\n\n{details}",
                            queue.name, queue.id
                        ),
                    })
                }
            },
            Action::AddMcpServer { draft, enabled } => match self.mcp_servers.add(draft, enabled).await {
                Err(error) => ToolOutput::error(describe(error)),
                Ok(view) => {
                    self.changed(ConfigurationArea::McpServers);
                    ToolOutput::text(mcp_server_result(&view))
                }
            },
        }
    }

    fn changed(&self, area: ConfigurationArea) {
        self.events.publish(CoreEvent::ConfigurationChanged(area));
    }

    fn queue_summary(&self, queue: &OrchestrationQueue) -> Value {
        let agents: Vec<Value> =
            queue.agent_ids.iter().map(|id| json!({ "id": id, "name": self.agents.find(id).map(|a| a.name) })).collect();
        json!({
            "id": queue.id,
            "name": queue.name,
            "builtIn": queue.is_built_in,
            "agents": agents,
            "planApproval": queue.flow.plan_approval,
            "publication": queue.flow.publication,
            "stepPolicies": queue.flow.step_policies,
            "recovery": queue.flow.recovery,
            "maxUnattendedReturns": queue.flow.max_unattended_returns,
        })
    }

    /// Agentes na ordem e como a fila anda, para o cartão de aprovação.
    fn queue_details(&self, agent_ids: &[String], flow: &QueueFlow) -> String {
        let agents: Vec<String> = agent_ids
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let line = format!("{}. {}", index + 1, self.agents.find(id).map_or_else(|| id.clone(), |a| a.name));
                match flow.step_policies.get(id).filter(|approval| **approval != ResultApproval::Never) {
                    Some(approval) => format!("{line} ({}: {})", tr("aprovação do resultado", "result approval"), result_approval_label(*approval)),
                    None => line,
                }
            })
            .collect();
        let (plan_label, publication_label) = (tr("Aprovação do plano", "Plan approval"), tr("Publicação", "Publishing"));
        let recovery_label = tr("Quando der errado", "When something goes wrong");
        format!(
            "{}\n\n{plan_label}: {}\n{publication_label}: {}\n{recovery_label}: {}",
            agents.join("\n"),
            plan_approval_label(flow.plan_approval),
            publication_label_of(flow.publication),
            recovery_label_of(flow)
        )
    }
}

fn agent_draft(args: CreateAgentArgs) -> AgentDraft {
    let glyph = args.glyph.filter(|g| AGENT_GLYPHS.contains(&g.as_str())).unwrap_or_else(|| DEFAULT_GLYPH.into());
    let color = args.color.map(|c| c.trim().to_ascii_uppercase()).filter(|c| AGENT_COLORS.contains(&c.as_str()));
    AgentDraft {
        name: args.name,
        description: args.description,
        system_prompt: args.instructions,
        appearance: AgentAppearance { glyph, color: color.unwrap_or_else(|| DEFAULT_COLOR.into()) },
        models: Vec::new(),
        model_source: ModelSource::Global,
        phase: args.phase,
    }
}

/// Os valores dos segredos nunca vêm do LLM: o cadastro guarda só os nomes, e o usuário preenche na tela.
fn mcp_server_draft(args: AddMcpServerArgs) -> Result<McpServerDraft, String> {
    let entries = args.secret_names.into_iter().map(|name| SecretEntry { name, value: Some(String::new()) }).collect();
    let transport = match args.transport.as_str() {
        "stdio" => McpTransportDraft::Stdio { command: args.command, args: args.args, env: entries },
        "http" => McpTransportDraft::Http { url: args.url, headers: entries },
        other => {
            return Err(match locale() {
                Locale::PtBr => format!("Transporte \"{other}\" desconhecido: use stdio ou http."),
                Locale::En => format!("Unknown transport \"{other}\": use stdio or http."),
            })
        }
    };
    Ok(McpServerDraft { id: None, name: args.name, transport })
}

fn agent_summary(agent: &AgentProfile) -> Value {
    json!({
        "id": agent.id,
        "name": agent.name,
        "role": agent.role,
        "description": agent.description,
        "builtIn": agent.is_built_in,
        "canJoinQueues": agent.is_orchestrated,
    })
}

fn agent_details(draft: &AgentDraft) -> String {
    let mut lines = Vec::new();
    if !draft.description.is_empty() {
        lines.push(draft.description.clone());
    }
    lines.push(format!("{}: {}", tr("LLM", "LLM"), tr("o global dos agentes", "the agents' global one")));
    lines.push(format!("{}: {}", tr("Fase", "Phase"), phase_label(draft.phase)));
    lines.push(String::new());
    lines.push(tr("Instruções:", "Instructions:").to_string());
    lines.push(draft.system_prompt.clone());
    lines.join("\n")
}

/// A fase do agente por extenso, como no editor.
fn phase_label(phase: AgentPhase) -> &'static str {
    match phase {
        AgentPhase::Free => tr("Livre", "Free"),
        AgentPhase::Preparation => tr("Preparação", "Preparation"),
        AgentPhase::Development => tr("Desenvolvimento", "Development"),
        AgentPhase::Validation => tr("Validação", "Validation"),
        AgentPhase::PostDelivery => tr("Pós-entrega", "Post-delivery"),
    }
}

fn mcp_server_details(transport: &McpTransport) -> String {
    let (target, secrets_label) = match transport {
        McpTransport::Stdio { command, args, .. } => {
            let command_line = std::iter::once(command.as_str()).chain(args.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
            let label = tr("Comando (roda no seu computador)", "Command (runs on your computer)");
            (format!("{label}: {command_line}"), tr("Variáveis", "Variables"))
        }
        McpTransport::Http { url, .. } => (format!("URL: {url}"), tr("Cabeçalhos", "Headers")),
    };
    match transport.secret_names() {
        [] => target,
        names => format!(
            "{target}\n{secrets_label} {}: {}",
            tr("que você preenche em Integrações MCP", "you fill in under MCP integrations"),
            names.join(", ")
        ),
    }
}

fn mcp_server_result(view: &McpServerView) -> String {
    let name = &view.name;
    match (view.status, locale()) {
        (McpServerStatus::Connected, Locale::PtBr) => format!(
            "Servidor \"{name}\" cadastrado e conectado, com {} ferramentas. Elas chegam aos agentes a partir da próxima mensagem.",
            view.tools.len()
        ),
        (McpServerStatus::Connected, Locale::En) => format!(
            "Server \"{name}\" registered and connected, with {} tools. They reach the agents from the next message on.",
            view.tools.len()
        ),
        (McpServerStatus::Disabled, Locale::PtBr) => format!(
            "Servidor \"{name}\" cadastrado desligado. O usuário precisa informar {} em Configurações > Integrações MCP e \
             ligar o servidor.",
            view.transport.secret_names().join(", ")
        ),
        (McpServerStatus::Disabled, Locale::En) => format!(
            "Server \"{name}\" registered disabled. The user needs to enter {} in Settings > MCP integrations and turn the server on.",
            view.transport.secret_names().join(", ")
        ),
        (_, Locale::PtBr) => format!(
            "Servidor \"{name}\" cadastrado, mas a conexão falhou: {}. O usuário pode corrigir em Configurações > Integrações MCP.",
            view.error.as_deref().unwrap_or("sem resposta")
        ),
        (_, Locale::En) => format!(
            "Server \"{name}\" registered, but the connection failed: {}. The user can fix it in Settings > MCP integrations.",
            view.error.as_deref().unwrap_or("no response")
        ),
    }
}

fn plan_approval_label(approval: PlanApproval) -> &'static str {
    match approval {
        PlanApproval::Always => tr("sempre", "always"),
        PlanApproval::WhenInDoubt => tr("só com dúvidas", "only with doubts"),
        PlanApproval::Never => tr("nunca", "never"),
    }
}

fn result_approval_label(approval: ResultApproval) -> &'static str {
    match approval {
        ResultApproval::Always => tr("sempre", "always"),
        ResultApproval::WhenInDoubt => tr("só com dúvidas", "only with doubts"),
        ResultApproval::Never => tr("nunca", "never"),
    }
}

fn publication_label_of(mode: PublicationMode) -> &'static str {
    match mode {
        PublicationMode::OnClick => tr("ao clicar em Publicar", "when clicking Publish"),
        PublicationMode::Automatic => tr("automática", "automatic"),
        PublicationMode::ApproveEachStep => tr("aprovando cada passo", "approving each step"),
    }
}

fn recovery_label_of(flow: &QueueFlow) -> String {
    let returns = flow.max_unattended_returns;
    match (flow.recovery, locale()) {
        (RecoveryMode::Orchestrator, Locale::PtBr) => format!("o Orquestrador resolve (vezes seguidas sem chamar você: até {returns})"),
        (RecoveryMode::Orchestrator, Locale::En) => format!("the Orchestrator handles it (times in a row without calling you: up to {returns})"),
        (RecoveryMode::AskFirst, _) => tr("perguntar antes de continuar", "ask before continuing").into(),
    }
}

fn text_preview(summary: &str, content: String) -> ToolPreview {
    ToolPreview { summary: summary.to_string(), content: Some(content), format: PreviewFormat::Text }
}

fn json_output<T: serde::Serialize>(value: &T) -> ToolOutput {
    ToolOutput::text(serde_json::to_string_pretty(value).unwrap_or_default())
}

/// A mensagem do erro, como a tela mostraria.
fn describe(error: AppError) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::providers::all_providers;
    use crate::adapters::outbound::seed::default_agents;
    use crate::adapters::outbound::storage::memory::{InMemoryAgentRepository, InMemorySecretStore};
    use crate::application::catalog_service::CatalogService;
    use crate::application::ports::SecretStore;

    struct NoEvents;
    impl EventPublisher for NoEvents {
        fn publish(&self, _: CoreEvent) {}
    }

    fn tools() -> (AppTools, Arc<McpServerService>, Arc<InMemorySecretStore>) {
        let catalog = Arc::new(CatalogService::new(all_providers(&std::env::temp_dir().join("orquestra-testes"), true)));
        let agents = Arc::new(AgentService::new(default_agents, catalog, Arc::new(InMemoryAgentRepository::default())));
        let (servers, secrets, ..) = crate::application::mcp_server_service::tests::service();
        (AppTools::new(agents, servers.clone(), Arc::new(NoEvents)), servers, secrets)
    }

    #[tokio::test]
    async fn a_server_that_needs_tokens_starts_disabled_without_values() {
        let (tools, servers, secrets) = tools();
        let arguments = json!({
            "name": "Sentry", "transport": "stdio", "command": "npx", "args": ["-y", "servidor-sentry"], "secretNames": ["SENTRY_TOKEN"],
        });
        let prepared = tools.prepare(AppTool::AddMcpServer, arguments).unwrap();
        let preview = prepared.preview.clone().unwrap().content.unwrap();
        assert!(preview.contains("npx -y servidor-sentry") && preview.contains("SENTRY_TOKEN"), "{preview}");

        let output = tools.run(prepared).await;
        assert!(!output.is_error && output.content[0]["text"].as_str().unwrap().contains("desligado"), "{output:?}");
        let server = servers.list().await.into_iter().find(|s| s.name == "Sentry").expect("aparece em Integrações MCP");
        assert!(!server.enabled, "sem o token, não tenta conectar");
        assert_eq!(server.transport.secret_names(), ["SENTRY_TOKEN"]);
        assert_eq!(secrets.get(&format!("mcp:{}:env:sentry_token", server.id)).unwrap(), None, "nenhum valor vazio no cofre");
    }

    #[test]
    fn the_appearance_falls_back_and_unknown_transports_are_refused() {
        let (tools, ..) = tools();
        let arguments = json!({ "name": "Doc", "instructions": "Documenta.", "glyph": "inexistente", "color": "#8250df" });
        let prepared = tools.prepare(AppTool::CreateAgent, arguments).unwrap();
        let Action::CreateAgent(draft) = prepared.action else { panic!("criar agente") };
        assert_eq!((draft.appearance.glyph.as_str(), draft.appearance.color.as_str()), ("bolt", "#8250DF"));

        let error = tools.prepare(AppTool::AddMcpServer, json!({ "name": "X", "transport": "websocket" })).unwrap_err();
        assert!(error.contains("websocket"));
        let error = tools.prepare(AppTool::AddMcpServer, json!({ "name": "gitlab", "transport": "http", "url": "ftp://x" })).unwrap_err();
        assert!(error.contains("http"), "as mesmas validações da tela: {error}");
    }
}
