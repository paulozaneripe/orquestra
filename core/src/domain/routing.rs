//! Escolha automática de quem atende um pedido numa fila: o LLM do Orquestrador lê o pedido e escolhe uma das opções do
//! destinos (a fila inteira, só um agente, até um agente, de um agente em diante ou continuar a execução parada com um agente dela), e se o pedido é
//! só de consulta. A escolha é validada aqui contra as opções reais; ela nunca dá mais permissão do que o menu daria.
use serde::{Deserialize, Serialize};

use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::AfterRecipient;

/// Que tipo de destino o pedido tem. As chaves são contrato com a interface, com o banco e com o LLM do Orquestrador: não
/// renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteKind {
    /// Pedido novo pela fila inteira.
    WholeQueue,
    /// Pedido novo só para um agente (`RequestReach::OnlyAgent`).
    OnlyAgent,
    /// Pedido novo da fila do início até um agente (`RequestReach::UpToAgent`).
    UpToAgent,
    /// Pedido novo de um agente em diante (`RequestReach::FromAgent`).
    FromAgent,
    /// A mensagem continua a execução parada com um agente dela (`AfterRecipient`).
    Resume,
}

/// Um destino da mensagem, como o envio o recebe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteChoice {
    pub kind: RouteKind,
    /// O agente (ausente na fila inteira).
    #[serde(default)]
    pub agent_id: Option<String>,
    /// Ao continuar a execução parada: como ela segue depois dele.
    #[serde(default)]
    pub after: Option<AfterRecipient>,
    /// Pedido novo só de consulta: sem alterar arquivos nem publicar.
    #[serde(default)]
    pub read_only: bool,
}

impl RouteChoice {
    /// A escolha só com o que vale no tipo dela: a fila inteira sem agente; o modo depois do agente só ao continuar a
    /// execução (seguir a fila, se não veio).
    pub fn normalized(kind: RouteKind, agent_id: Option<String>, after: Option<AfterRecipient>, read_only: bool) -> Self {
        let agent_id = if kind == RouteKind::WholeQueue { None } else { agent_id };
        let after = if kind == RouteKind::Resume { Some(after.unwrap_or_default()) } else { None };
        Self { kind, agent_id, after, read_only }
    }
}

/// O que o LLM do Orquestrador decidiu, já validado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "decision")]
pub enum RouteDecision {
    /// Quem atende, com o motivo curto (vai para a linha da conversa).
    Route { choice: RouteChoice, reason: String },
    /// Pedido ambíguo: nada começa; a pergunta e as opções vão para o usuário.
    Clarify { question: String, options: Vec<RouteOption> },
}

/// Uma resposta possível à pergunta de esclarecimento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteOption {
    pub label: String,
    pub choice: RouteChoice,
}

/// A escolha automática que levou a mensagem: fica na mensagem do usuário e aparece numa linha discreta abaixo dela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteNote {
    pub choice: RouteChoice,
    pub reason: String,
    /// Histórico visual. Somente a escolha validada controla a execução.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<RouteTurn>,
    #[serde(default)]
    pub manual: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteTurn {
    pub question: String,
    pub options: Vec<String>,
    pub answer: String,
    pub clarification: bool,
}

/// Para onde a mensagem pode ir agora: os agentes de um pedido novo (vazio se a fila espera uma decisão) e com quem a
/// execução parada pode continuar, em quais modos.
#[derive(Debug, Clone, Default)]
pub struct RouteOptions {
    pub request_agent_ids: Vec<String>,
    pub resume: Vec<(String, Vec<AfterRecipient>)>,
    /// O agente que o usuário chamou com @: é ele quem atende; a escolha decide só o que vem depois dele.
    pub mentioned_agent_id: Option<String>,
}

impl RouteOptions {
    /// A escolha cabe no menu: agente conhecido, modo oferecido e só consulta só num pedido novo.
    pub fn validate(&self, choice: &RouteChoice) -> Result<(), String> {
        let agent = choice.agent_id.as_deref();
        let keeps_mention = self.mentioned_agent_id.as_deref().is_none_or(|id| agent == Some(id) && choice.kind != RouteKind::UpToAgent);
        let is_request_agent = |id: &str| self.request_agent_ids.iter().any(|known| known == id);
        let valid = match choice.kind {
            RouteKind::WholeQueue => !self.request_agent_ids.is_empty() && agent.is_none(),
            RouteKind::OnlyAgent | RouteKind::UpToAgent | RouteKind::FromAgent => agent.is_some_and(is_request_agent),
            RouteKind::Resume => {
                let after = choice.after.unwrap_or_default();
                !choice.read_only
                    && agent.is_some_and(|id| self.resume.iter().any(|(known, modes)| known == id && modes.contains(&after)))
            }
        };
        if valid && keeps_mention {
            return Ok(());
        }
        Err(match locale() {
            Locale::PtBr => format!("A escolha automática não cabe nas opções da fila ({choice:?})."),
            Locale::En => format!("The automatic choice doesn't fit the queue's options ({choice:?})."),
        })
    }
}

/// A resposta do LLM do Orquestrador, como ele a escreve (um objeto JSON; o resto do texto é ignorado).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDecision {
    kind: String,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    after: Option<AfterRecipient>,
    #[serde(default)]
    read_only: bool,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    question: String,
    #[serde(default)]
    options: Vec<RawOption>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOption {
    label: String,
    kind: RouteKind,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    after: Option<AfterRecipient>,
    #[serde(default)]
    read_only: bool,
}

/// Lê e valida a decisão. Uma escolha fora do menu (ou uma pergunta sem opções válidas) é erro: nada começa por palpite.
pub fn parse_decision(text: &str, options: &RouteOptions) -> Result<RouteDecision, String> {
    let json = text.find('{').zip(text.rfind('}')).filter(|(start, end)| start < end).map(|(start, end)| &text[start..=end]);
    let raw: RawDecision = json.and_then(|json| serde_json::from_str(json).ok()).ok_or_else(|| unreadable_reply().to_string())?;
    if raw.kind == "clarify" {
        let options: Vec<RouteOption> = raw
            .options
            .into_iter()
            .map(|option| RouteOption {
                label: option.label.trim().to_string(),
                choice: RouteChoice::normalized(option.kind, option.agent_id, option.after, option.read_only),
            })
            .filter(|option| !option.label.is_empty() && options.validate(&option.choice).is_ok())
            .collect();
        if raw.question.trim().is_empty() || options.is_empty() {
            return Err(unreadable_reply().into());
        }
        return Ok(RouteDecision::Clarify { question: raw.question.trim().to_string(), options });
    }
    let kind: RouteKind = serde_json::from_value(serde_json::Value::String(raw.kind)).map_err(|_| unreadable_reply().to_string())?;
    let choice = RouteChoice::normalized(kind, raw.agent_id, raw.after, raw.read_only);
    options.validate(&choice)?;
    Ok(RouteDecision::Route { choice, reason: raw.reason.trim().to_string() })
}

fn unreadable_reply() -> &'static str {
    tr(
        "O LLM do Orquestrador não respondeu no formato esperado: nada foi executado.",
        "The Orchestrator LLM didn't reply in the expected format: nothing was run.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> RouteOptions {
        RouteOptions {
            request_agent_ids: vec!["planner".into(), "developer".into(), "tester".into()],
            resume: vec![("reviewer".into(), vec![AfterRecipient::FollowQueue, AfterRecipient::ReturnToPrevious])],
            mentioned_agent_id: None,
        }
    }

    #[test]
    fn an_agent_called_with_a_mention_is_never_replaced() {
        let mentioned = |id: &str| RouteOptions { mentioned_agent_id: Some(id.into()), ..options() };
        for kept in ["onlyAgent", "fromAgent"] {
            assert!(parse_decision(&format!("{{\"kind\":\"{kept}\",\"agentId\":\"tester\"}}"), &mentioned("tester")).is_ok(), "{kept}");
        }
        assert!(parse_decision("{\"kind\":\"resume\",\"agentId\":\"reviewer\"}", &mentioned("reviewer")).is_ok());
        for refused in [
            "{\"kind\":\"wholeQueue\"}",
            "{\"kind\":\"onlyAgent\",\"agentId\":\"developer\"}",
            "{\"kind\":\"upToAgent\",\"agentId\":\"tester\"}",
        ] {
            assert!(parse_decision(refused, &mentioned("tester")).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_choice_from_the_menu_is_read_and_anything_outside_it_is_refused() {
        let decision = parse_decision(
            "Claro: {\"kind\":\"onlyAgent\",\"agentId\":\"planner\",\"readOnly\":true,\"reason\":\"só análise\"} fim",
            &options(),
        )
        .unwrap();
        let RouteDecision::Route { choice, reason } = decision else { panic!("era uma escolha") };
        assert_eq!((choice.kind, choice.agent_id.as_deref(), choice.read_only, reason.as_str()), (RouteKind::OnlyAgent, Some("planner"), true, "só análise"));

        let resume = parse_decision("{\"kind\":\"resume\",\"agentId\":\"reviewer\",\"after\":\"returnToPrevious\"}", &options()).unwrap();
        assert!(matches!(resume, RouteDecision::Route { choice: RouteChoice { kind: RouteKind::Resume, .. }, .. }));

        for refused in [
            "{\"kind\":\"onlyAgent\",\"agentId\":\"publisher\"}",
            "{\"kind\":\"resume\",\"agentId\":\"reviewer\",\"after\":\"resolveBlocker\"}",
            "{\"kind\":\"resume\",\"agentId\":\"reviewer\",\"readOnly\":true}",
            "{\"kind\":\"everything\"}",
            "sem JSON nenhum",
        ] {
            assert!(parse_decision(refused, &options()).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_question_keeps_only_the_options_that_fit_the_menu() {
        let text = "{\"kind\":\"clarify\",\"question\":\"Quem revisa?\",\"options\":[\
            {\"label\":\"O Revisor da execução\",\"kind\":\"resume\",\"agentId\":\"reviewer\"},\
            {\"label\":\"O Publicador\",\"kind\":\"onlyAgent\",\"agentId\":\"publisher\"}]}";
        let RouteDecision::Clarify { question, options } = parse_decision(text, &options()).unwrap() else { panic!("era pergunta") };
        assert_eq!((question.as_str(), options.len(), options[0].choice.after), ("Quem revisa?", 1, Some(AfterRecipient::FollowQueue)));
        let none_fit = "{\"kind\":\"clarify\",\"question\":\"?\",\"options\":[{\"label\":\"x\",\"kind\":\"onlyAgent\",\"agentId\":\"x\"}]}";
        assert!(parse_decision(none_fit, &super::tests::options()).is_err());
    }

    #[test]
    fn the_whole_queue_needs_a_new_request_to_be_possible() {
        let waiting = RouteOptions { request_agent_ids: Vec::new(), ..options() };
        assert!(parse_decision("{\"kind\":\"wholeQueue\"}", &waiting).is_err());
        assert!(parse_decision("{\"kind\":\"wholeQueue\",\"agentId\":\"tester\"}", &options()).is_ok(), "o agente sobra e cai");
    }
}
