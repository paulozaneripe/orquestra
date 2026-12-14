//! Partes do protocolo MCP comuns aos clientes do Orquestra (o YouTrack e os servidores personalizados): versão, cabeçalho
//! da sessão e leitura das respostas JSON-RPC, que chegam como JSON ou como eventos (SSE).
use serde_json::Value;

use crate::domain::locale::tr;

/// Versão do protocolo MCP pedida na conexão.
pub const PROTOCOL_VERSION: &str = "2025-06-18";
/// Cabeçalho com o id da sessão que o servidor HTTP devolve no `initialize`.
pub const SESSION_HEADER: &str = "Mcp-Session-Id";
/// Cabeçalho com a versão do protocolo, enviado depois da abertura (transporte HTTP streamable).
pub const PROTOCOL_HEADER: &str = "MCP-Protocol-Version";

/// Resultado da resposta JSON-RPC (`Err` = a mensagem de erro do servidor, ou resposta sem resultado).
pub fn parse_reply(body: &str, is_stream: bool) -> Result<Value, String> {
    let messages: Vec<Value> = if is_stream {
        sse_data(body).iter().filter_map(|data| serde_json::from_str(data).ok()).collect()
    } else {
        serde_json::from_str(body).into_iter().collect()
    };
    // A resposta é a mensagem com `result` ou `error` (o fluxo pode trazer avisos antes).
    let reply = messages
        .into_iter()
        .find(|m| m.get("result").is_some() || m.get("error").is_some())
        .ok_or_else(|| tr("resposta sem resultado.", "reply without a result.").to_string())?;
    reply_result(&reply)
}

/// `result` de uma resposta JSON-RPC, ou a mensagem do `error`.
pub fn reply_result(reply: &Value) -> Result<Value, String> {
    if let Some(error) = reply.get("error") {
        let message = error["message"].as_str().unwrap_or(tr("erro sem descrição", "error without a description"));
        return Err(message.to_string());
    }
    Ok(reply["result"].clone())
}

/// O `data` de cada evento SSE (linhas `data:` seguidas se juntam com quebra de linha).
fn sse_data(body: &str) -> Vec<String> {
    let mut events = Vec::new();
    let mut current: Option<String> = None;
    for line in body.lines() {
        if let Some(data) = line.strip_prefix("data:") {
            let data = data.strip_prefix(' ').unwrap_or(data);
            match &mut current {
                Some(text) => {
                    text.push('\n');
                    text.push_str(data);
                }
                None => current = Some(data.to_string()),
            }
        } else if line.trim().is_empty() {
            events.extend(current.take());
        }
    }
    events.extend(current);
    events
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_json_and_event_stream_replies() {
        let json = r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}"#;
        assert_eq!(parse_reply(json, false), Ok(json!({ "tools": [] })));

        let stream = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\ndata: \"result\":{\"ok\":true}}\n\n";
        assert_eq!(parse_reply(stream, true), Ok(json!({ "ok": true })), "aviso antes; resposta em duas linhas data:");

        let error = r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32602,"message":"Unknown tool"}}"#;
        assert_eq!(parse_reply(error, false), Err("Unknown tool".to_string()));
        assert!(parse_reply(r#"{"jsonrpc":"2.0"}"#, false).is_err());
    }
}
