//! Adaptador de entrada: o servidor local que as CLIs dos provedores (Claude Code e Codex) recebem a cada resposta, em
//! 127.0.0.1 numa porta livre. Em `/mcp`, o servidor MCP das ferramentas do GitLab e do YouTrack (Streamable HTTP só com
//! respostas JSON); em `/hook`, os pedidos do hook das CLIs sobre as ferramentas próprias delas (`cli_hooks`). Cada pedido
//! traz o token da resposta (`Authorization: Bearer`); sem um token vivo, nada responde. A regra das chamadas fica na
//! central de ferramentas.
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use tokio::net::TcpListener;

use super::cli_hooks;
use crate::application::ports::TOOL_SERVER_NAME;
use crate::application::tool_hub::{ToolHub, ToolHubError, ToolServerAddress};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::tools::ToolAccess;

const MCP_PATH: &str = "/mcp";
const HOOK_PATH: &str = "/hook";
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Versões do protocolo MCP aceitas, a preferida primeiro.
const SUPPORTED_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const INSTRUCTIONS_PT_BR: &str = "Ferramentas das integrações conectadas ao Orquestra, com o acesso do usuário. Consultas rodam direto; \
ações que alteram algo podem esperar a aprovação do usuário no chat.";
const INSTRUCTIONS_EN: &str = "Tools of the integrations connected to Orquestra, with the user's access. Queries run right away; actions \
that change something may wait for the user's approval in the chat.";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const SESSION_ENDED: i64 = -32000;

/// Sobe o servidor e devolve os endereços do MCP e do hook.
pub async fn start(hub: Arc<ToolHub>) -> Result<ToolServerAddress, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| format!("servidor de ferramentas não subiu: {e}"))?;
    let address = listener.local_addr().map_err(|e| format!("servidor de ferramentas sem endereço: {e}"))?;
    tokio::spawn(async move {
        loop {
            let stream = match listener.accept().await {
                Ok((stream, _)) => stream,
                Err(error) => {
                    eprintln!("[orquestra-core] conexão de ferramenta recusada: {error}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let hub = hub.clone();
            tokio::spawn(async move {
                let service = service_fn(move |request| {
                    let hub = hub.clone();
                    async move { Ok::<_, Infallible>(handle(&hub, request).await) }
                });
                let _ = http1::Builder::new().serve_connection(TokioIo::new(stream), service).await;
            });
        }
    });
    Ok(ToolServerAddress {
        mcp_url: format!("http://{address}{MCP_PATH}"),
        hook_url: format!("http://{address}{HOOK_PATH}"),
        english_hook_url: format!("http://{address}{HOOK_PATH}{}", cli_hooks::ENGLISH_HOOK_SUFFIX),
    })
}

async fn handle(hub: &ToolHub, request: Request<Incoming>) -> Response<Full<Bytes>> {
    let path = request.uri().path().to_string();
    let is_hook = path == HOOK_PATH || path.strip_prefix(HOOK_PATH) == Some(cli_hooks::ENGLISH_HOOK_SUFFIX);
    if path != MCP_PATH && !is_hook {
        return status(StatusCode::NOT_FOUND);
    }
    // Navegadores mandam Origin e as CLIs não: uma página aberta na máquina não alcança as ferramentas.
    if request.headers().contains_key(header::ORIGIN) {
        return status(StatusCode::FORBIDDEN);
    }
    let Some(token) = bearer_token(request.headers()).filter(|token| hub.has_session(token)) else {
        return status(StatusCode::UNAUTHORIZED);
    };
    // Sem fluxo de eventos do servidor (GET) nem fim de sessão (DELETE): o token já acaba com a resposta.
    if request.method() != Method::POST {
        return status(StatusCode::METHOD_NOT_ALLOWED);
    }
    let body = match Limited::new(request.into_body(), MAX_BODY_BYTES).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => return status(StatusCode::PAYLOAD_TOO_LARGE),
    };
    if is_hook {
        return hook_reply(hub, &token, &body).await;
    }
    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(error) => return rpc_reply(Value::Null, Err((PARSE_ERROR, format!("{} {error}", tr("JSON inválido:", "Invalid JSON:"))))),
    };
    if !message.is_object() {
        let error = tr("envie uma mensagem JSON-RPC por pedido", "send one JSON-RPC message per request");
        return rpc_reply(Value::Null, Err((INVALID_REQUEST, error.into())));
    }
    // Avisos e respostas do cliente não têm resposta.
    let Some(id) = message.get("id").cloned() else { return status(StatusCode::ACCEPTED) };
    let method = message["method"].as_str().unwrap_or_default();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    rpc_reply(id, dispatch(hub, &token, method, params).await)
}

async fn dispatch(hub: &ToolHub, token: &str, method: &str, params: Value) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => {
            let requested = params["protocolVersion"].as_str().unwrap_or_default();
            let version = SUPPORTED_VERSIONS.into_iter().find(|v| *v == requested).unwrap_or(SUPPORTED_VERSIONS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": TOOL_SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                "instructions": tr(INSTRUCTIONS_PT_BR, INSTRUCTIONS_EN),
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            let tools = hub.list_tools(token).await.map_err(session_error)?;
            let tools: Vec<Value> = tools
                .into_iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.definition.description,
                        "inputSchema": tool.definition.input_schema,
                        "annotations": { "readOnlyHint": tool.definition.access == ToolAccess::Read },
                    })
                })
                .collect();
            Ok(json!({ "tools": tools }))
        }
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Err((INVALID_PARAMS, tr("falta o nome da ferramenta", "the tool name is missing").into()));
            };
            let arguments = params.get("arguments").cloned().filter(|a| !a.is_null()).unwrap_or_else(|| json!({}));
            let output = hub.call_tool(token, name, arguments).await.map_err(session_error)?;
            Ok(json!({ "content": output.content, "isError": output.is_error }))
        }
        _ => Err((
            METHOD_NOT_FOUND,
            match locale() {
                Locale::PtBr => format!("método '{method}' não existe"),
                Locale::En => format!("method '{method}' does not exist"),
            },
        )),
    }
}

/// Resposta ao hook: o texto que a CLI lê no stdout dele (vazio = segue normalmente).
async fn hook_reply(hub: &ToolHub, token: &str, body: &[u8]) -> Response<Full<Bytes>> {
    let Ok(payload) = serde_json::from_slice::<Value>(body) else { return status(StatusCode::BAD_REQUEST) };
    match cli_hooks::handle(hub, token, &payload).await {
        Ok(output) => {
            let text = output.map(|output| output.to_string()).unwrap_or_default();
            let mut response = Response::new(Full::new(Bytes::from(text)));
            response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
            response
        }
        Err(ToolHubError::UnknownSession) => status(StatusCode::UNAUTHORIZED),
    }
}

fn session_error(error: ToolHubError) -> (i64, String) {
    match error {
        ToolHubError::UnknownSession => {
            (SESSION_ENDED, tr("a resposta deste token já terminou", "the reply of this token has already ended").into())
        }
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer "))?.trim();
    (!token.is_empty()).then(|| token.to_string())
}

fn rpc_reply(id: Value, outcome: Result<Value, (i64, String)>) -> Response<Full<Bytes>> {
    let message = match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    };
    let mut response = Response::new(Full::new(Bytes::from(message.to_string())));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

fn status(code: StatusCode) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::new()));
    *response.status_mut() = code;
    response
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use super::*;
    use crate::application::events::CoreEvent;
    use crate::application::ports::{EventPublisher, IntegrationAccess, ToolDefinition, ToolOutput, ToolSource};
    use crate::application::tool_hub::{IntegrationCredentials, ToolSessionContext};
    use crate::domain::effort::PermissionMode;
    use crate::domain::setup::IntegrationKind;
    use crate::domain::tools::PublishingApproval;

    struct Connected;
    impl IntegrationCredentials for Connected {
        fn access(&self, _: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
            Ok(Some(IntegrationAccess { base_url: "https://g".into(), token: "t".into() }))
        }
    }

    struct Silent;
    impl EventPublisher for Silent {
        fn publish(&self, _: CoreEvent) {}
    }

    struct Echo;
    #[async_trait]
    impl ToolSource for Echo {
        fn kind(&self) -> IntegrationKind {
            IntegrationKind::Gitlab
        }

        async fn list_tools(&self, _: &IntegrationAccess) -> Result<Vec<ToolDefinition>, String> {
            Ok(vec![ToolDefinition { name: "echo".into(), description: "repete".into(), summary: None, input_schema: json!({ "type": "object" }), access: ToolAccess::Read }])
        }

        async fn call_tool(&self, _: &IntegrationAccess, _: &str, arguments: Value) -> Result<ToolOutput, String> {
            Ok(ToolOutput::text(arguments["text"].as_str().unwrap_or_default()))
        }
    }

    async fn post(url: &str, token: Option<&str>, body: Value) -> reqwest::Response {
        let mut request = reqwest::Client::new().post(url).json(&body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        request.send().await.unwrap()
    }

    #[tokio::test]
    async fn speaks_mcp_over_http_with_the_reply_token() {
        let hub = Arc::new(ToolHub::new(vec![Arc::new(Echo)], Arc::new(Connected), Arc::new(Silent)));
        let address = start(hub.clone()).await.unwrap();
        hub.serve_at(address.clone());
        let url = address.mcp_url;
        let session = hub.open_session(ToolSessionContext { conversation_id: "c".into(), message_id: "m".into(), permission_mode: PermissionMode::Ask, publishing_approval: PublishingApproval::Always, offers_app_tools: false, publisher_chat: false, allows_sending_out: true });
        let token = session.endpoint().unwrap().token;

        let init = post(&url, Some(&token), json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } })).await;
        let init: Value = init.json().await.unwrap();
        assert_eq!((init["result"]["protocolVersion"].as_str(), init["result"]["serverInfo"]["name"].as_str()), (Some("2025-03-26"), Some("orquestra")));

        let notified = post(&url, Some(&token), json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await;
        assert_eq!(notified.status(), StatusCode::ACCEPTED);

        let list: Value = post(&url, Some(&token), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).await.json().await.unwrap();
        assert_eq!(list["result"]["tools"][0]["name"], "gitlab_echo");
        assert_eq!(list["result"]["tools"][0]["annotations"]["readOnlyHint"], true);

        let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "gitlab_echo", "arguments": { "text": "oi" } } });
        let called: Value = post(&url, Some(&token), call.clone()).await.json().await.unwrap();
        assert_eq!(called["result"], json!({ "content": [{ "type": "text", "text": "oi" }], "isError": false }));

        let unknown: Value = post(&url, Some(&token), json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" })).await.json().await.unwrap();
        assert_eq!(unknown["error"]["code"], METHOD_NOT_FOUND);

        assert_eq!(post(&url, None, call.clone()).await.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(post(&url, Some("inventado"), call.clone()).await.status(), StatusCode::UNAUTHORIZED);
        let from_page = reqwest::Client::new().post(&url).bearer_auth(&token).header("Origin", "https://site").json(&call).send().await.unwrap();
        assert_eq!(from_page.status(), StatusCode::FORBIDDEN, "páginas da web não chegam às ferramentas");

        drop(session);
        assert_eq!(post(&url, Some(&token), call).await.status(), StatusCode::UNAUTHORIZED, "o token acaba com a resposta");
    }

    #[tokio::test]
    async fn the_cli_hook_gets_the_decision_in_its_own_format() {
        let hub = Arc::new(ToolHub::new(Vec::new(), Arc::new(Connected), Arc::new(Silent)));
        let address = start(hub.clone()).await.unwrap();
        hub.serve_at(address.clone());
        let session = hub.open_session(ToolSessionContext { conversation_id: "c".into(), message_id: "m".into(), permission_mode: PermissionMode::Plan, publishing_approval: PublishingApproval::Always, offers_app_tools: false, publisher_chat: false, allows_sending_out: true });
        let token = session.endpoint().unwrap().token;
        let hook = |command: &str| json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command }, "tool_use_id": "t", "cwd": "C:/r" });

        let english = post(&address.english_hook_url, Some(&token), hook("git status")).await;
        assert_eq!(english.status(), StatusCode::OK, "o hook em inglês é o mesmo hook");
        assert_eq!(post(&format!("{}/xx", address.hook_url), Some(&token), hook("ls")).await.status(), StatusCode::NOT_FOUND);
        let read = post(&address.hook_url, Some(&token), hook("git status")).await;
        assert_eq!((read.status(), read.text().await.unwrap()), (StatusCode::OK, String::new()), "consulta segue sem resposta");
        let denied: Value = post(&address.hook_url, Some(&token), hook("npm install")).await.json().await.unwrap();
        assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny", "só planejar recusa comandos");
        let done = json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_use_id": "t", "tool_response": "Exit code: 0" });
        assert_eq!(post(&address.hook_url, Some(&token), done).await.status(), StatusCode::OK);
        assert_eq!(post(&address.hook_url, Some("inventado"), hook("ls")).await.status(), StatusCode::UNAUTHORIZED);
    }
}
