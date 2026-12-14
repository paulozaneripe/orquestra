//! Ferramentas do YouTrack: o servidor MCP que o próprio YouTrack oferece (`<url>/mcp`, desde a 2025.3), repassado aos
//! agentes pelo Orquestra. O YouTrack não marca quais ferramentas só consultam: a classificação fica aqui.
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

use super::mcp_protocol::{self, PROTOCOL_VERSION, SESSION_HEADER};
use super::http_client;
use crate::application::ports::{IntegrationAccess, ToolDefinition, ToolOutput, ToolSource};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::setup::IntegrationKind;
use crate::domain::tools::ToolAccess;

/// Ferramenta do YouTrack que o Orquestra conhece: se só consulta e o que faz, em português e em inglês, para a tela (o
/// YouTrack descreve em inglês, e é essa descrição original que os agentes recebem).
struct KnownTool {
    name: &'static str,
    access: ToolAccess,
    summary_pt_br: &'static str,
    summary_en: &'static str,
}

impl KnownTool {
    fn summary(&self) -> &'static str {
        tr(self.summary_pt_br, self.summary_en)
    }
}

const fn read(name: &'static str, summary_pt_br: &'static str, summary_en: &'static str) -> KnownTool {
    KnownTool { name, access: ToolAccess::Read, summary_pt_br, summary_en }
}

const fn write(name: &'static str, summary_pt_br: &'static str, summary_en: &'static str) -> KnownTool {
    KnownTool { name, access: ToolAccess::Write, summary_pt_br, summary_en }
}

/// As ferramentas do YouTrack 2026.1. Uma ferramenta nova do YouTrack conta como escrita até entrar aqui, e na tela
/// aparece com a descrição em inglês.
const KNOWN_TOOLS: &[KnownTool] = &[
    read("get_current_user", "Dados do usuário dono do token.", "Data of the user who owns the token."),
    read(
        "get_issue",
        "Detalhes de uma tarefa ou rascunho: resumo, descrição, tags, campos e os últimos comentários.",
        "Details of an issue or draft: summary, description, tags, fields and the latest comments.",
    ),
    read("get_issue_comments", "Comentários de uma tarefa.", "Comments of an issue."),
    read(
        "get_issue_fields_schema",
        "Campos de um projeto (Tipo, Estado, Prioridade...) e os valores que cada um aceita.",
        "Fields of a project (Type, State, Priority...) and the values each one accepts.",
    ),
    read("get_project", "Detalhes completos de um projeto.", "Full details of a project."),
    read("get_saved_issue_searches", "Buscas salvas como favoritas pelo usuário.", "Searches saved as favorites by the user."),
    read("get_user_group_members", "Membros de um grupo ou da equipe de um projeto.", "Members of a group or of a project team."),
    read("find_projects", "Busca projetos pelo nome ou pela chave.", "Searches projects by name or key."),
    read("find_user", "Busca usuários pelo nome, login ou e-mail.", "Searches users by name, login or email."),
    read("find_user_groups", "Busca grupos de usuários pelo nome.", "Searches user groups by name."),
    read(
        "search_issues",
        "Busca tarefas com a linguagem de consulta do YouTrack: projeto, responsável, estado, datas, texto...",
        "Searches issues with the YouTrack query language: project, assignee, state, dates, text...",
    ),
    read("search_articles", "Busca artigos da base de conhecimento.", "Searches knowledge base articles."),
    read("get_article", "Conteúdo de um artigo da base de conhecimento.", "Content of a knowledge base article."),
    write("add_issue_comment", "Comenta numa tarefa, em nome do usuário do token.", "Comments on an issue, on behalf of the token's user."),
    write(
        "change_issue_assignee",
        "Troca o responsável de uma tarefa, ou tira o responsável.",
        "Changes the assignee of an issue, or removes the assignee.",
    ),
    write("create_article", "Cria um artigo na base de conhecimento.", "Creates a knowledge base article."),
    write(
        "create_draft_issue",
        "Cria um rascunho de tarefa, visível só para o usuário do token.",
        "Creates a draft issue, visible only to the token's user.",
    ),
    write("create_issue", "Cria uma tarefa num projeto.", "Creates an issue in a project."),
    write("link_issues", "Liga duas tarefas: subtarefa, duplicada, relacionada...", "Links two issues: subtask, duplicate, related..."),
    write("log_work", "Aponta tempo trabalhado numa tarefa.", "Logs time worked on an issue."),
    write("manage_issue_tags", "Adiciona ou remove uma tag de uma tarefa.", "Adds or removes a tag from an issue."),
    write("update_article", "Altera um artigo da base de conhecimento.", "Changes a knowledge base article."),
    write(
        "update_issue",
        "Altera uma tarefa: resumo, descrição, campos (Estado, Tipo, Prioridade...), estrela e voto.",
        "Changes an issue: summary, description, fields (State, Type, Priority...), star and vote.",
    ),
];

/// Algumas consultas do YouTrack (buscas grandes) demoram.
const TIMEOUT: Duration = Duration::from_secs(90);

pub struct YoutrackTools {
    client: Client,
    /// Sessão MCP aberta no YouTrack: endereço, token e o id que o servidor deu.
    session: Mutex<Option<McpSession>>,
}

#[derive(Clone)]
struct McpSession {
    base_url: String,
    token: String,
    id: Option<String>,
}

impl YoutrackTools {
    pub fn new() -> Self {
        Self { client: http_client(TIMEOUT), session: Mutex::default() }
    }

    /// Chama um método do servidor MCP do YouTrack. Se a sessão tiver expirado, abre outra e tenta uma vez mais. A sessão é
    /// compartilhada, mas as chamadas correm em paralelo (os juízes da fila consultam ao mesmo tempo).
    async fn request(&self, access: &IntegrationAccess, method: &str, params: Value) -> Result<Value, String> {
        let reusable = self.session.lock().unwrap().clone().filter(|s| s.base_url == access.base_url && s.token == access.token);
        let mut current = match reusable {
            Some(current) => current,
            None => self.open(access).await?,
        };
        let reply = match self.post(&current, method, &params).await {
            Err(PostError::SessionExpired) => {
                current = self.open(access).await?;
                self.post(&current, method, &params).await
            }
            other => other,
        };
        *self.session.lock().unwrap() = Some(current);
        reply.map_err(PostError::message)
    }

    /// Abre a sessão MCP: `initialize` e o aviso `notifications/initialized`.
    async fn open(&self, access: &IntegrationAccess) -> Result<McpSession, String> {
        let mut session = McpSession { base_url: access.base_url.clone(), token: access.token.clone(), id: None };
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "Orquestra", "version": env!("CARGO_PKG_VERSION") },
        });
        let response = self.send(&session, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params })).await?;
        session.id = response.headers().get(SESSION_HEADER).and_then(|v| v.to_str().ok()).map(str::to_string);
        read_reply(response).await.map_err(|error| match error {
            // Na abertura, 404 não é sessão vencida: o endereço não tem o servidor MCP.
            PostError::SessionExpired => tr(
                "O YouTrack não tem servidor MCP nesse endereço (ele existe a partir da versão 2025.3).",
                "YouTrack has no MCP server at this address (it exists starting from version 2025.3).",
            )
            .to_string(),
            other => other.message(),
        })?;
        // O YouTrack responde ao aviso com um corpo JSON-RPC inválido ({"jsonrpc":"2.0"}): só o status importa.
        let notified = self.send(&session, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
        if !notified.status().is_success() {
            return Err(PostError::Http(notified.status()).message());
        }
        Ok(session)
    }

    async fn post(&self, session: &McpSession, method: &str, params: &Value) -> Result<Value, PostError> {
        let response = self.send(session, json!({ "jsonrpc": "2.0", "id": 2, "method": method, "params": params })).await?;
        read_reply(response).await
    }

    async fn send(&self, session: &McpSession, body: Value) -> Result<reqwest::Response, PostError> {
        let mut request = self
            .client
            .post(format!("{}/mcp", session.base_url))
            .bearer_auth(&session.token)
            .header(reqwest::header::ACCEPT, "application/json, text/event-stream")
            .json(&body);
        if let Some(id) = &session.id {
            request = request.header(SESSION_HEADER, id);
        }
        request.send().await.map_err(|e| PostError::Network(e.to_string()))
    }
}

#[async_trait]
impl ToolSource for YoutrackTools {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::Youtrack
    }

    async fn list_tools(&self, access: &IntegrationAccess) -> Result<Vec<ToolDefinition>, String> {
        let result = self.request(access, "tools/list", json!({})).await?;
        let tools = result["tools"]
            .as_array()
            .ok_or(tr("O YouTrack não devolveu a lista de ferramentas.", "YouTrack did not return the list of tools."))?;
        Ok(tools.iter().filter_map(definition).collect())
    }

    async fn call_tool(&self, access: &IntegrationAccess, name: &str, arguments: Value) -> Result<ToolOutput, String> {
        let result = self.request(access, "tools/call", json!({ "name": name, "arguments": arguments })).await?;
        Ok(ToolOutput {
            content: result.get("content").cloned().unwrap_or_else(|| json!([])),
            is_error: result["isError"].as_bool().unwrap_or(false),
        })
    }
}

/// Ferramenta da lista do YouTrack, com o schema como ele manda (as duas CLIs aceitam).
fn definition(tool: &Value) -> Option<ToolDefinition> {
    let name = tool["name"].as_str()?;
    let known = KNOWN_TOOLS.iter().find(|known| known.name == name);
    Some(ToolDefinition {
        name: name.to_string(),
        description: tool["description"].as_str().unwrap_or_default().to_string(),
        summary: known.map(|known| known.summary().to_string()),
        input_schema: tool.get("inputSchema").cloned().unwrap_or_else(|| json!({ "type": "object" })),
        access: ToolAccess::known_or_write(known.map(|known| known.access)),
    })
}

enum PostError {
    Network(String),
    Http(StatusCode),
    SessionExpired,
    Protocol(String),
}

impl PostError {
    fn message(self) -> String {
        match (self, locale()) {
            (PostError::Network(error), Locale::PtBr) => {
                format!("Não foi possível falar com o YouTrack ({error}). Verifique a rede ou a VPN.")
            }
            (PostError::Network(error), Locale::En) => format!("Could not reach YouTrack ({error}). Check the network or the VPN."),
            (PostError::Http(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN), _) => tr(
                "O YouTrack recusou o token. Conecte-o de novo em Configurações > Integrações.",
                "YouTrack rejected the token. Connect it again in Settings > Integrations.",
            )
            .into(),
            (PostError::Http(status), Locale::PtBr) => format!("O YouTrack respondeu com erro (HTTP {}).", status.as_u16()),
            (PostError::Http(status), Locale::En) => format!("YouTrack responded with an error (HTTP {}).", status.as_u16()),
            (PostError::SessionExpired, _) => tr("A sessão com o YouTrack expirou.", "The YouTrack session expired.").into(),
            (PostError::Protocol(message), _) => format!("YouTrack: {message}"),
        }
    }
}

impl From<PostError> for String {
    fn from(error: PostError) -> Self {
        error.message()
    }
}

/// Resultado da resposta JSON-RPC, que chega como JSON ou como eventos (SSE) com o JSON no `data:`.
async fn read_reply(response: reqwest::Response) -> Result<Value, PostError> {
    let status = response.status();
    // Sessão desconhecida pelo servidor (expirou ou o servidor reiniciou): o MCP manda abrir outra.
    if status == StatusCode::NOT_FOUND {
        return Err(PostError::SessionExpired);
    }
    if !status.is_success() {
        return Err(PostError::Http(status));
    }
    let is_stream = response.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("text/event-stream"));
    let body = response.text().await.map_err(|e| PostError::Network(e.to_string()))?;
    parse_reply(&body, is_stream)
}

fn parse_reply(body: &str, is_stream: bool) -> Result<Value, PostError> {
    mcp_protocol::parse_reply(body, is_stream).map_err(PostError::Protocol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_errors_keep_the_server_message() {
        let error = r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32602,"message":"Unknown tool"}}"#;
        assert!(matches!(parse_reply(error, false), Err(PostError::Protocol(m)) if m == "Unknown tool"));
    }

    #[test]
    fn only_known_reads_skip_the_approval() {
        let tool = |name: &str| definition(&json!({ "name": name, "description": "d", "inputSchema": { "type": "object" } })).unwrap();
        assert_eq!(tool("search_issues").access, ToolAccess::Read);
        assert_eq!(tool("add_issue_comment").access, ToolAccess::Write);
        assert_eq!(tool("delete_issue").access, ToolAccess::Write, "nova no YouTrack: escrita até ser classificada");
        assert_eq!(tool("search_issues").description, "d", "os agentes recebem a descrição do YouTrack");
        assert!(tool("search_issues").summary.unwrap().starts_with("Busca tarefas"));
        assert_eq!(tool("delete_issue").summary, None);
        assert_eq!(KNOWN_TOOLS.iter().filter(|t| t.access == ToolAccess::Read).count(), 13);
        assert!(definition(&json!({ "description": "sem nome" })).is_none());
    }

    #[test]
    fn summaries_follow_the_language() {
        use crate::domain::locale::with_locale;
        let tool = || definition(&json!({ "name": "search_issues", "description": "d" })).unwrap();
        assert!(with_locale(Locale::En, tool).summary.unwrap().starts_with("Searches issues"));
        assert!(KNOWN_TOOLS.iter().all(|known| !known.summary_pt_br.is_empty() && !known.summary_en.is_empty()));
        assert_eq!(with_locale(Locale::En, || PostError::SessionExpired.message()), "The YouTrack session expired.");
    }
}
