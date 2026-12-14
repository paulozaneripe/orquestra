//! Conexões com os servidores MCP personalizados: processos locais (stdio) e servidores HTTP streamable. Cada servidor
//! tem uma conexão aberta, reaproveitada entre as chamadas; se o cadastro mudar ou o processo terminar, a próxima chamada
//! abre outra.
mod http;
mod stdio;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::application::ports::{McpConnector, McpTarget, McpToolInfo, ToolOutput, TOOL_CALL_TIMEOUT_SECS};
use crate::domain::locale::{locale, Locale};
use crate::domain::mcp_server::McpTransport;

/// Listar as ferramentas é rápido; um servidor que não responde nisso está com problema.
const LIST_TIMEOUT: Duration = Duration::from_secs(60);
/// Uma ferramenta pode demorar tanto quanto as CLIs esperam por ela.
const CALL_TIMEOUT: Duration = Duration::from_secs(TOOL_CALL_TIMEOUT_SECS);
/// A abertura pode baixar o pacote do servidor na primeira vez (`npx -y`, `uvx`).
const OPEN_TIMEOUT: Duration = Duration::from_secs(180);
/// Limite de páginas da lista de ferramentas (protege contra um cursor que nunca acaba).
const MAX_PAGES: usize = 20;

/// Canal JSON-RPC já inicializado com um servidor.
#[async_trait]
trait McpChannel: Send + Sync {
    async fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String>;
    /// O processo terminou (stdio): a próxima chamada abre outro.
    fn is_closed(&self) -> bool;
}

type OpenChannel = (McpTarget, Arc<dyn McpChannel>);
/// Uma vaga por servidor: abrir um servidor lento não segura os outros.
type Slot = Arc<tokio::sync::Mutex<Option<OpenChannel>>>;

pub struct McpServerConnector {
    slots: Mutex<HashMap<String, Slot>>,
}

impl McpServerConnector {
    pub fn new() -> Self {
        Self { slots: Mutex::default() }
    }

    fn slot(&self, server_id: &str) -> Slot {
        self.slots.lock().unwrap().entry(server_id.to_string()).or_default().clone()
    }

    /// A conexão aberta com o servidor, ou uma nova se não houver, se o cadastro mudou ou se o processo terminou.
    async fn channel(&self, target: &McpTarget) -> Result<Arc<dyn McpChannel>, String> {
        let slot = self.slot(&target.server_id);
        let mut current = slot.lock().await;
        if let Some((known, channel)) = current.as_ref() {
            if known == target && !channel.is_closed() {
                return Ok(channel.clone());
            }
        }
        // Solta a anterior antes de abrir: no stdio, o processo antigo termina aqui.
        *current = None;
        let channel: Arc<dyn McpChannel> = match &target.transport {
            McpTransport::Stdio { .. } => Arc::new(stdio::StdioChannel::open(target, OPEN_TIMEOUT).await?),
            McpTransport::Http { .. } => Arc::new(http::HttpChannel::open(target, OPEN_TIMEOUT).await?),
        };
        *current = Some((target.clone(), channel.clone()));
        Ok(channel)
    }
}

#[async_trait]
impl McpConnector for McpServerConnector {
    async fn list_tools(&self, target: &McpTarget) -> Result<Vec<McpToolInfo>, String> {
        let channel = self.channel(target).await?;
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let params = cursor.as_ref().map_or_else(|| json!({}), |cursor| json!({ "cursor": cursor }));
            let result = channel.request("tools/list", params, LIST_TIMEOUT).await?;
            let page = result["tools"].as_array().ok_or_else(|| match locale() {
                Locale::PtBr => format!("O servidor {} não devolveu a lista de ferramentas.", target.name),
                Locale::En => format!("The server {} did not return the list of tools.", target.name),
            })?;
            tools.extend(page.iter().filter_map(tool_info));
            cursor = result["nextCursor"].as_str().filter(|c| !c.is_empty()).map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }

    async fn call_tool(&self, target: &McpTarget, name: &str, arguments: Value) -> Result<ToolOutput, String> {
        let channel = self.channel(target).await?;
        let result = channel.request("tools/call", json!({ "name": name, "arguments": arguments }), CALL_TIMEOUT).await?;
        Ok(ToolOutput {
            content: result.get("content").cloned().unwrap_or_else(|| json!([])),
            is_error: result["isError"].as_bool().unwrap_or(false),
        })
    }

    async fn disconnect(&self, server_id: &str) {
        let slot = self.slots.lock().unwrap().remove(server_id);
        if let Some(slot) = slot {
            *slot.lock().await = None;
        }
    }
}

/// Ferramenta da lista do servidor, com o schema como ele manda.
fn tool_info(tool: &Value) -> Option<McpToolInfo> {
    Some(McpToolInfo {
        name: tool["name"].as_str()?.to_string(),
        description: tool["description"].as_str().unwrap_or_default().to_string(),
        input_schema: tool.get("inputSchema").cloned().unwrap_or_else(|| json!({ "type": "object" })),
        read_only_hint: tool["annotations"]["readOnlyHint"].as_bool().unwrap_or(false),
    })
}

/// Mensagem de tempo esgotado esperando o servidor.
fn timeout_message(name: &str, timeout: Duration) -> String {
    match locale() {
        Locale::PtBr => format!("O servidor {name} não respondeu em {} s.", timeout.as_secs()),
        Locale::En => format!("The server {name} did not respond within {} s.", timeout.as_secs()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_tools_and_the_read_only_hint() {
        let tool = tool_info(&json!({
            "name": "ler_nota",
            "description": "Lê uma nota",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "string" } } },
            "annotations": { "readOnlyHint": true }
        }))
        .unwrap();
        assert_eq!(tool.name, "ler_nota");
        assert!(tool.read_only_hint);
        let bare = tool_info(&json!({ "name": "gravar" })).unwrap();
        assert!(!bare.read_only_hint);
        assert_eq!(bare.input_schema, json!({ "type": "object" }));
        assert!(tool_info(&json!({ "description": "sem nome" })).is_none());
    }

    /// O servidor de notas dos testes E2E, rodado pelo Node (sem o Node na máquina, o teste não tem o que conferir).
    fn notes_server(env: Vec<(String, String)>) -> Option<McpTarget> {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../desktop/e2e/fixtures/mcp-notas.mjs");
        let has_node = std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
        if !has_node {
            eprintln!("Node ausente: teste do servidor stdio pulado");
            return None;
        }
        Some(McpTarget {
            server_id: "notas".into(),
            name: "Notas".into(),
            transport: McpTransport::Stdio {
                command: "node".into(),
                args: vec![script.display().to_string()],
                env: env.iter().map(|(name, _)| name.clone()).collect(),
            },
            secrets: env,
        })
    }

    #[tokio::test]
    async fn talks_to_a_local_server_and_keeps_it_open() {
        let Some(target) = notes_server(vec![("NOTAS_PREFIXO".into(), "[x] ".into())]) else { return };
        let connector = McpServerConnector::new();
        let tools = connector.list_tools(&target).await.unwrap();
        let listed: Vec<(&str, bool)> = tools.iter().map(|t| (t.name.as_str(), t.read_only_hint)).collect();
        assert_eq!(listed, [("listar_notas", true), ("gravar_nota", false)]);

        let saved = connector.call_tool(&target, "gravar_nota", json!({ "texto": "ligar" })).await.unwrap();
        assert_eq!(saved, ToolOutput::text("Nota guardada (2 no total)."));
        // O mesmo processo responde: a nota gravada continua lá, com a variável do cadastro.
        let listed = connector.call_tool(&target, "listar_notas", json!({})).await.unwrap();
        assert_eq!(listed, ToolOutput::text("comprar café\n[x] ligar"));
        let unknown = connector.call_tool(&target, "apagar", json!({})).await.unwrap();
        assert!(unknown.is_error);

        // Desconectar encerra o processo: a próxima chamada abre outro, sem a nota.
        connector.disconnect("notas").await;
        let listed = connector.call_tool(&target, "listar_notas", json!({})).await.unwrap();
        assert_eq!(listed, ToolOutput::text("comprar café"));
    }
}
