//! "Quando der errado": quando um agente reprova ou bloqueia, o Orquestrador (o mesmo LLM da escolha automática) lê o
//! motivo e decide quem refaz, ou para e espera o usuário. A decisão é validada aqui contra quem pode receber o trabalho:
//! ela nunca pula as paradas da fila, e depois de algumas voltas seguidas sem o usuário a execução o espera.
use serde::{Deserialize, Serialize};

use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};

/// O que deu errado na vez de um agente. As chaves são persistidas e vão à interface: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    /// O Testador, o Revisor (ou o painel de juízes) ou um agente personalizado reprovou.
    Rejected,
    /// O Desenvolvedor encontrou um bloqueio.
    Blocked,
}

/// Um modelo escolhido para o Orquestrador (o provedor e o modelo, sem o esforço).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    pub provider_id: String,
    pub model: String,
}

/// O LLM do Orquestrador do pedido, como estava nas Configurações quando ele começou. Sem modelo: o padrão (o pequeno do
/// LLM global); sem esforço: o do provedor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestratorLlm {
    #[serde(default)]
    pub model: Option<ModelChoice>,
    #[serde(default)]
    pub effort: Option<Effort>,
}

/// A decisão do Orquestrador, já conferida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryDecision {
    /// Quem refaz (numa reprovação) ou resolve (num bloqueio), e por quê.
    SendTo { agent_id: String, reason: String },
    /// A fila para e espera o usuário (falta uma decisão dele, ou as voltas não avançam), e por quê.
    AskUser { reason: String },
}

/// A sugestão do Orquestrador guardada para o cartão do usuário.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverySuggestion {
    pub agent_id: String,
    pub reason: String,
}

/// O problema que espera o usuário (`RunStatus::AwaitingRecovery`): o que deu errado, com quem, o que o Orquestrador
/// sugere e quem mais pode refazer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRecovery {
    pub trouble: Trouble,
    /// Quem reprovou ou bloqueou.
    pub agent_id: String,
    /// A mensagem com a reprovação ou o bloqueio: o cartão aparece logo abaixo dela.
    pub message_id: String,
    /// `None`: o Orquestrador não sugeriu ninguém (pediu o usuário, ou não respondeu).
    #[serde(default)]
    pub suggestion: Option<RecoverySuggestion>,
    /// Por que a fila parou: o motivo do Orquestrador, as voltas seguidas sem o usuário ou a falha dele.
    pub reason: String,
    /// Quem o usuário pode escolher no cartão, na ordem da fila.
    #[serde(default)]
    pub candidate_ids: Vec<String>,
    /// Sem sugestão, quem recebe a mensagem do usuário: o Desenvolvedor numa reprovação, quem costuma resolver num bloqueio
    /// (ou o mais próximo que pode refazer).
    #[serde(default)]
    pub fallback_agent_id: Option<String>,
}

impl PendingRecovery {
    /// Quem refaz com a mensagem que o usuário escreveu: o sugerido ou, sem sugestão, o de sempre.
    pub fn message_target(&self) -> Option<&str> {
        self.suggestion.as_ref().map(|suggestion| suggestion.agent_id.as_str()).or(self.fallback_agent_id.as_deref())
    }

    /// O usuário pode mandar o trabalho a este agente pelo cartão.
    pub fn accepts(&self, agent_id: &str) -> bool {
        self.candidate_ids.iter().any(|id| id == agent_id) || self.message_target() == Some(agent_id)
    }
}

/// O que o usuário escolhe no cartão. As chaves vêm da interface: não renomear.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RecoveryChoice {
    /// Manda o trabalho a um agente: o sugerido pelo Orquestrador ou outro que pode refazer.
    SendTo { agent_id: String },
    /// Termina reprovada ou bloqueada (uma mensagem ainda continua dali).
    End,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDecision {
    kind: String,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    reason: String,
}

/// Lê a resposta do Orquestrador (um objeto JSON, mesmo com texto em volta) e confere que o agente escolhido é um dos que
/// podem receber o trabalho (`candidates`). `Err` = fora do formato ou fora das opções.
pub fn parse_recovery(text: &str, candidates: &[String]) -> Result<RecoveryDecision, String> {
    let json = text.find('{').zip(text.rfind('}')).filter(|(start, end)| start < end).map(|(start, end)| &text[start..=end]);
    let raw: RawDecision = json.and_then(|json| serde_json::from_str(json).ok()).ok_or_else(|| unreadable_reply().to_string())?;
    let reason = raw.reason.trim().to_string();
    match raw.kind.as_str() {
        "askUser" => Ok(RecoveryDecision::AskUser { reason }),
        "sendTo" => {
            let agent_id = raw.agent_id.filter(|id| candidates.contains(id)).ok_or_else(|| agent_not_offered().to_string())?;
            Ok(RecoveryDecision::SendTo { agent_id, reason })
        }
        _ => Err(unreadable_reply().into()),
    }
}

fn unreadable_reply() -> &'static str {
    tr("O Orquestrador respondeu fora do formato esperado.", "The Orchestrator answered outside the expected format.")
}

fn agent_not_offered() -> &'static str {
    tr("O Orquestrador escolheu um agente que não pode receber este trabalho.", "The Orchestrator picked an agent that can't take this work.")
}

/// Não há o problema esperando o usuário que a ação supõe.
pub fn no_recovery_awaiting() -> &'static str {
    tr("Não há um problema esperando a sua decisão nesta conversa.", "There is no problem awaiting your decision in this conversation.")
}

/// O agente escolhido no cartão não pode receber este trabalho.
pub fn recovery_choice_unavailable() -> &'static str {
    tr("Essa opção não está disponível para este problema.", "That option isn't available for this problem.")
}

/// Por que a fila parou depois das voltas seguidas sem o usuário.
pub fn unattended_reason(returns: u8) -> String {
    match locale() {
        Locale::PtBr if returns == 1 => "O trabalho já foi refeito 1 vez sem você.".into(),
        Locale::En if returns == 1 => "The work has already been redone once without you.".into(),
        Locale::PtBr => format!("O trabalho já foi refeito {returns} vezes seguidas sem você."),
        Locale::En => format!("The work has already been redone {returns} times in a row without you."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_decision_is_read_from_the_json_and_only_offered_agents_are_accepted() {
        let candidates = ["planner".to_string(), "developer".to_string()];
        let reply = "Claro: {\"kind\":\"sendTo\",\"agentId\":\"planner\",\"reason\":\" a arquitetura mudou \"}";
        assert_eq!(
            parse_recovery(reply, &candidates),
            Ok(RecoveryDecision::SendTo { agent_id: "planner".into(), reason: "a arquitetura mudou".into() })
        );
        assert_eq!(
            parse_recovery(r#"{"kind":"askUser","reason":"falta decidir o banco"}"#, &candidates),
            Ok(RecoveryDecision::AskUser { reason: "falta decidir o banco".into() })
        );
        assert!(parse_recovery(r#"{"kind":"sendTo","agentId":"publisher","reason":"x"}"#, &candidates).is_err(), "fora das opções");
        assert!(parse_recovery(r#"{"kind":"sendTo","reason":"x"}"#, &candidates).is_err(), "sem agente");
        assert!(parse_recovery(r#"{"kind":"skipStops"}"#, &candidates).is_err(), "tipo desconhecido");
        assert!(parse_recovery("não sei", &candidates).is_err());
    }

    #[test]
    fn keys_are_stable() {
        assert_eq!(serde_json::to_value(Trouble::Rejected).unwrap(), "rejected");
        assert_eq!(serde_json::to_value(Trouble::Blocked).unwrap(), "blocked");
        let choice = |json| serde_json::from_value::<RecoveryChoice>(json).unwrap();
        assert_eq!(choice(serde_json::json!({ "kind": "sendTo", "agentId": "planner" })), RecoveryChoice::SendTo { agent_id: "planner".into() });
        assert_eq!(choice(serde_json::json!({ "kind": "end" })), RecoveryChoice::End);
        let llm = OrchestratorLlm { model: Some(ModelChoice { provider_id: "demo".into(), model: "demo-echo".into() }), effort: None };
        assert_eq!(serde_json::to_value(&llm).unwrap(), serde_json::json!({ "model": { "providerId": "demo", "model": "demo-echo" }, "effort": null }));
    }
}
