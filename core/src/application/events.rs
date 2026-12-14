use serde::Serialize;

use crate::application::ports::ChatActivity;
use crate::domain::conversation::{ConversationSummary, Message};
use crate::domain::orchestration::{Run, Verdict};
use crate::domain::provider::ProviderInfo;
use crate::domain::tools::ToolActivity;

/// Eventos emitidos pelo núcleo. `method()` é o nome do evento no protocolo: contrato.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    ChatDelta(ChatDelta),
    /// O que o modelo está fazendo e quantos tokens gerou, para a linha de status durante a resposta.
    ChatProgress(ChatProgress),
    ChatDone(ChatDone),
    ChatError(ChatErrorEvent),
    ConversationUpdated(ConversationSummary),
    /// Um agente da fila começou a responder (ou o núcleo escreveu uma nota, como o veredito do painel).
    MessageCreated(MessageCreated),
    /// A execução da fila mudou de estado ou de agente.
    RunUpdated(RunUpdated),
    /// Provedores mudaram (credencial conectada ou modelos descobertos na API).
    CatalogUpdated(Vec<ProviderInfo>),
    /// Um agente chamou uma ferramenta (ou ela pede aprovação, ou terminou).
    ToolActivity(ToolActivity),
    /// O chat livre criou algo na configuração (agente, fila ou servidor MCP): a interface relê aquela lista.
    ConfigurationChanged(ConfigurationArea),
}

/// Parte da configuração que mudou. Valores serializados são contrato com a interface: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConfigurationArea {
    Agents,
    Queues,
    McpServers,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigurationChanged {
    area: ConfigurationArea,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatDelta {
    pub conversation_id: String,
    pub message_id: String,
    pub delta: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatProgress {
    pub conversation_id: String,
    pub message_id: String,
    pub activity: Option<ChatActivity>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatDone {
    pub conversation_id: String,
    pub message_id: String,
    pub finish_reason: FinishReason,
    /// Veredito lido da resposta (Testador e juízes da fila).
    pub verdict: Option<Verdict>,
    /// Contexto ocupado nesta resposta (entrada + saída, em tokens).
    pub context_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatErrorEvent {
    pub conversation_id: String,
    pub message_id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageCreated {
    pub conversation_id: String,
    pub message: Message,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunUpdated {
    pub conversation_id: String,
    pub run: Run,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FinishReason {
    Stop,
    Cancelled,
    /// A resposta foi cortada pelo limite de tokens de saída.
    Length,
}

impl CoreEvent {
    pub fn method(&self) -> &'static str {
        match self {
            CoreEvent::ChatDelta(_) => "chat.delta",
            CoreEvent::ChatProgress(_) => "chat.progress",
            CoreEvent::ChatDone(_) => "chat.done",
            CoreEvent::ChatError(_) => "chat.error",
            CoreEvent::ConversationUpdated(_) => "conversation.updated",
            CoreEvent::MessageCreated(_) => "message.created",
            CoreEvent::RunUpdated(_) => "run.updated",
            CoreEvent::CatalogUpdated(_) => "catalog.updated",
            CoreEvent::ToolActivity(_) => "tool.activity",
            CoreEvent::ConfigurationChanged(_) => "configuration.changed",
        }
    }

    pub fn payload(&self) -> serde_json::Value {
        let value = match self {
            CoreEvent::ChatDelta(e) => serde_json::to_value(e),
            CoreEvent::ChatProgress(e) => serde_json::to_value(e),
            CoreEvent::ChatDone(e) => serde_json::to_value(e),
            CoreEvent::ChatError(e) => serde_json::to_value(e),
            CoreEvent::ConversationUpdated(e) => serde_json::to_value(e),
            CoreEvent::MessageCreated(e) => serde_json::to_value(e),
            CoreEvent::RunUpdated(e) => serde_json::to_value(e),
            CoreEvent::CatalogUpdated(e) => serde_json::to_value(e),
            CoreEvent::ToolActivity(e) => serde_json::to_value(e),
            CoreEvent::ConfigurationChanged(area) => serde_json::to_value(ConfigurationChanged { area: *area }),
        };
        value.unwrap_or(serde_json::Value::Null)
    }
}
