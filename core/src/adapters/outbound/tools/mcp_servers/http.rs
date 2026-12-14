//! Servidor MCP remoto no transporte HTTP streamable: cada pedido é um POST com o JSON-RPC, e a resposta chega como JSON
//! ou como eventos (SSE). Os cabeçalhos do cadastro (ex.: `Authorization`) vão em todos os pedidos.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

use super::{timeout_message, McpChannel};
use crate::adapters::outbound::tools::http_client;
use crate::adapters::outbound::tools::mcp_protocol::{parse_reply, PROTOCOL_HEADER, PROTOCOL_VERSION, SESSION_HEADER};
use crate::application::ports::{McpTarget, TOOL_CALL_TIMEOUT_SECS};
use crate::domain::locale::{locale, Locale};
use crate::domain::mcp_server::McpTransport;

pub(super) struct HttpChannel {
    client: Client,
    name: String,
    url: String,
    headers: HeaderMap,
    /// Id da sessão que o servidor deu na abertura (nem todo servidor dá).
    session: Mutex<Option<String>>,
    next_id: AtomicU64,
    open_timeout: Duration,
}

enum PostError {
    Network(String),
    Timeout(Duration),
    Http(StatusCode),
    /// O servidor não conhece mais a sessão (expirou ou reiniciou): abre outra.
    SessionExpired,
    Protocol(String),
}

impl HttpChannel {
    pub(super) async fn open(target: &McpTarget, timeout: Duration) -> Result<Self, String> {
        let McpTransport::Http { url, .. } = &target.transport else {
            unreachable!("canal HTTP aberto para um servidor stdio")
        };
        let mut headers = HeaderMap::new();
        for (name, value) in &target.secrets {
            let invalid = || match locale() {
                Locale::PtBr => format!("O cabeçalho \"{name}\" do servidor {} tem um valor inválido.", target.name),
                Locale::En => format!("The header \"{name}\" of the server {} has an invalid value.", target.name),
            };
            let header = HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid())?;
            let mut value = HeaderValue::from_str(value).map_err(|_| invalid())?;
            value.set_sensitive(true);
            headers.insert(header, value);
        }
        let channel = Self {
            client: http_client(Duration::from_secs(TOOL_CALL_TIMEOUT_SECS)),
            name: target.name.clone(),
            url: url.clone(),
            headers,
            session: Mutex::default(),
            next_id: AtomicU64::new(1),
            open_timeout: timeout,
        };
        channel.initialize().await.map_err(|error| channel.opening_message(error))?;
        Ok(channel)
    }

    /// Abertura: `initialize` (guarda o id da sessão) e o aviso `notifications/initialized`.
    async fn initialize(&self) -> Result<(), PostError> {
        *self.session.lock().unwrap() = None;
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "Orquestra", "version": env!("CARGO_PKG_VERSION") },
        });
        let body = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params });
        let response = self.send(&body, self.open_timeout, false).await?;
        let session = response.headers().get(SESSION_HEADER).and_then(|v| v.to_str().ok()).map(str::to_string);
        read_reply(response).await?;
        *self.session.lock().unwrap() = session;
        let notified = self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), self.open_timeout, true).await?;
        if !notified.status().is_success() {
            return Err(PostError::Http(notified.status()));
        }
        Ok(())
    }

    async fn post(&self, method: &str, params: &Value, timeout: Duration) -> Result<Value, PostError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        read_reply(self.send(&body, timeout, true).await?).await
    }

    async fn send(&self, body: &Value, timeout: Duration, opened: bool) -> Result<reqwest::Response, PostError> {
        let mut request = self
            .client
            .post(&self.url)
            .headers(self.headers.clone())
            .header(ACCEPT, "application/json, text/event-stream")
            .timeout(timeout)
            .json(body);
        if opened {
            request = request.header(PROTOCOL_HEADER, PROTOCOL_VERSION);
        }
        if let Some(session) = self.session.lock().unwrap().clone() {
            request = request.header(SESSION_HEADER, session);
        }
        request.send().await.map_err(|error| {
            if error.is_timeout() {
                PostError::Timeout(timeout)
            } else {
                PostError::Network(root_cause(&error))
            }
        })
    }

    /// Na abertura, 404 quer dizer que o endereço não tem servidor MCP.
    fn opening_message(&self, error: PostError) -> String {
        match (error, locale()) {
            (PostError::SessionExpired, Locale::PtBr) => format!(
                "O endereço {} não respondeu como servidor MCP (HTTP 404). Confira o endereço do servidor {}.",
                self.url, self.name
            ),
            (PostError::SessionExpired, Locale::En) => format!(
                "The address {} did not respond as an MCP server (HTTP 404). Check the address of the server {}.",
                self.url, self.name
            ),
            (other, _) => self.message(other),
        }
    }

    fn message(&self, error: PostError) -> String {
        let name = &self.name;
        match (error, locale()) {
            (PostError::Network(error), Locale::PtBr) => format!("Não foi possível falar com o servidor {name} ({error})."),
            (PostError::Network(error), Locale::En) => format!("Could not reach the server {name} ({error})."),
            (PostError::Timeout(timeout), _) => timeout_message(name, timeout),
            (PostError::Http(status @ (StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)), Locale::PtBr) => format!(
                "O servidor {name} recusou o acesso (HTTP {}). Confira os cabeçalhos dele em Configurações > Integrações MCP.",
                status.as_u16()
            ),
            (PostError::Http(status @ (StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)), Locale::En) => format!(
                "The server {name} refused access (HTTP {}). Check its headers in Settings > MCP integrations.",
                status.as_u16()
            ),
            (PostError::Http(status), Locale::PtBr) => format!("O servidor {name} respondeu com erro (HTTP {}).", status.as_u16()),
            (PostError::Http(status), Locale::En) => format!("The server {name} responded with an error (HTTP {}).", status.as_u16()),
            (PostError::SessionExpired, Locale::PtBr) => format!("A sessão com o servidor {name} expirou."),
            (PostError::SessionExpired, Locale::En) => format!("The session with the server {name} expired."),
            (PostError::Protocol(message), _) => format!("{name}: {message}"),
        }
    }
}

#[async_trait]
impl McpChannel for HttpChannel {
    async fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        match self.post(method, &params, timeout).await {
            Err(PostError::SessionExpired) => {
                self.initialize().await.map_err(|error| self.message(error))?;
                self.post(method, &params, timeout).await.map_err(|error| self.message(error))
            }
            other => other.map_err(|error| self.message(error)),
        }
    }

    /// A conexão HTTP não "termina": uma sessão vencida é reaberta no próximo pedido.
    fn is_closed(&self) -> bool {
        false
    }
}

async fn read_reply(response: reqwest::Response) -> Result<Value, PostError> {
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Err(PostError::SessionExpired);
    }
    if !status.is_success() {
        return Err(PostError::Http(status));
    }
    let is_stream = response.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("text/event-stream"));
    let body = response.text().await.map_err(|e| PostError::Network(root_cause(&e)))?;
    parse_reply(&body, is_stream).map_err(PostError::Protocol)
}

/// A causa de fundo de uma falha de rede (ex.: conexão recusada), em vez do "error sending request" genérico do reqwest.
fn root_cause(error: &reqwest::Error) -> String {
    let mut cause: &dyn std::error::Error = error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    cause.to_string()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_closed_address_reports_the_cause_and_not_the_generic_reqwest_text() {
        // A porta 9 (discard) não tem nada escutando nesta máquina: a conexão é recusada.
        let target = McpTarget {
            server_id: "s1".into(),
            name: "Remoto".into(),
            transport: McpTransport::Http { url: "http://127.0.0.1:9/mcp".into(), headers: vec![] },
            secrets: vec![],
        };
        let error = HttpChannel::open(&target, Duration::from_secs(10)).await.err().expect("a conexão deveria falhar");
        assert!(error.contains("Remoto"), "{error}");
        assert!(!error.contains("error sending request"), "{error}");
    }
}
