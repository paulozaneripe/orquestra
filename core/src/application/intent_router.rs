//! A escolha automática: o LLM do Orquestrador lê o pedido e escolhe para onde ele vai. É uma chamada curta, sem
//! ferramentas nem pasta de trabalho (como o título da conversa); a resposta é um JSON validado em `domain::routing`.
use std::time::Duration;

use crate::application::collecting_sink::CollectingSink;
use crate::application::ports::{AgentWorkspace, CancelSignal, ChatRequest, LlmProvider, PromptMessage};
use crate::domain::agent::AgentProfile;
use crate::domain::conversation::{Message, Role};
use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::AfterRecipient;
use crate::domain::routing::{parse_decision, RouteChoice, RouteDecision, RouteOptions};

/// Abre a instrução da escolha automática: o provedor de demonstração a reconhece para responder no formato.
pub const ROUTER_HEADING: &str = "[Escolha automática do Orquestra]";
pub const ROUTER_HEADING_EN: &str = "[Orquestra automatic choice]";

/// A escolha não pode segurar o pedido: sem resposta nesse prazo, o usuário escolhe à mão.
const ROUTE_TIMEOUT: Duration = Duration::from_secs(30);
/// O roteador só precisa do fim da conversa, cortado: cada mensagem e o conjunto têm teto.
const RECENT_MESSAGES: usize = 6;
const MESSAGE_CHARS: usize = 600;
const DESCRIPTION_CHARS: usize = 240;

const ROUTER_INSTRUCTION_PT_BR: &str = "Você decide quem atende o pedido do usuário numa fila de agentes de IA. Responda só com \
um objeto JSON, sem texto em volta. Escolha uma destas opções:
- {\"kind\":\"wholeQueue\",\"readOnly\":false,\"reason\":\"...\"}: a fila inteira, do início (um pedido de trabalho completo).
- {\"kind\":\"onlyAgent\",\"agentId\":\"...\",\"readOnly\":false,\"reason\":\"...\"}: só um agente (ex.: \"rode os testes de novo\" \
vai só ao Testador; \"analise a arquitetura\" vai só ao Planejador).
- {\"kind\":\"upToAgent\",\"agentId\":\"...\",\"readOnly\":false,\"reason\":\"...\"}: a fila do início até um agente, e para (ex.: \
\"implemente e teste, sem revisar\").
- {\"kind\":\"fromAgent\",\"agentId\":\"...\",\"readOnly\":false,\"reason\":\"...\"}: um agente e, depois dele, os seguintes da \
fila (ex.: \"o Desenvolvedor corrige e a fila segue\").
- {\"kind\":\"resume\",\"agentId\":\"...\",\"after\":\"followQueue\",\"reason\":\"...\"}: continuar a execução parada com um \
agente dela, só quando a lista de continuação existir. \"after\" é um dos modos listados para o agente: followQueue (os \
seguintes atuam depois dele), returnToPrevious (só ele atua e a execução volta a onde estava) ou resolveBlocker (ele resolve o \
bloqueio e o Desenvolvedor retoma).
- {\"kind\":\"clarify\",\"question\":\"...\",\"options\":[{\"label\":\"...\",\"kind\":\"...\",\"agentId\":\"...\"}]}: quando o \
pedido é ambíguo entre opções que mudam o resultado; cada opção é uma das acima.
Regras: \"readOnly\": true quando o pedido é só de análise, explicação ou consulta, sem alterar arquivos (ex.: \"sem \
implementar\", \"explique\", \"analise\"). Use só os agentId listados. Na dúvida entre fazer menos e fazer mais, faça menos. \
Um pedido de implementação completa usa wholeQueue. Para seguir a fila a partir de uma etapa, use fromAgent com o agente \
da etapa pedida, mesmo que o Planejador tenha respondido por último. Só use onlyAgent para trabalho isolado. \
\"reason\" é uma frase curta, no idioma do usuário, dizendo o \
porquê da escolha.";
const ROUTER_INSTRUCTION_EN: &str = "You decide who handles the user's request in a queue of AI agents. Reply only with a JSON \
object, with no text around it. Pick one of these options:
- {\"kind\":\"wholeQueue\",\"readOnly\":false,\"reason\":\"...\"}: the whole queue, from the start (a complete piece of work).
- {\"kind\":\"onlyAgent\",\"agentId\":\"...\",\"readOnly\":false,\"reason\":\"...\"}: just one agent (e.g. \"run the tests again\" \
goes only to the Tester; \"analyze the architecture\" goes only to the Planner).
- {\"kind\":\"upToAgent\",\"agentId\":\"...\",\"readOnly\":false,\"reason\":\"...\"}: the queue from the start up to one agent, then \
it stops (e.g. \"implement and test, no review\").
- {\"kind\":\"fromAgent\",\"agentId\":\"...\",\"readOnly\":false,\"reason\":\"...\"}: one agent and then the following ones in the \
queue (e.g. \"the Developer fixes it and the queue goes on\").
- {\"kind\":\"resume\",\"agentId\":\"...\",\"after\":\"followQueue\",\"reason\":\"...\"}: continue the stopped run with one of its \
agents, only when the continuation list exists. \"after\" is one of the modes listed for the agent: followQueue (the next \
agents act after them), returnToPrevious (only they act and the run goes back to where it was) or resolveBlocker (they resolve \
the blocker and the Developer resumes).
- {\"kind\":\"clarify\",\"question\":\"...\",\"options\":[{\"label\":\"...\",\"kind\":\"...\",\"agentId\":\"...\"}]}: when the \
request is ambiguous between options that change the outcome; each option is one of the above.
Rules: \"readOnly\": true when the request is only analysis, explanation or a question, without changing files (e.g. \
\"without implementing\", \"explain\", \"analyze\"). Use only the listed agentIds. When in doubt between doing less and doing \
more, do less. Use wholeQueue for complete implementation requests. To follow the queue from a stage, use fromAgent with \
the requested stage's agent even if the Planner replied last. Only use onlyAgent for isolated work. \"reason\" is a short sentence, in the user's \
language, saying why.";

/// O que a escolha automática considera: o pedido, a fila e para onde ele pode ir agora.
pub struct RouteInput<'a> {
    pub content: &'a str,
    pub queue_name: &'a str,
    /// Os agentes de um pedido novo, na ordem (vazio se só dá para continuar a execução).
    pub request_agents: &'a [AgentProfile],
    /// Com quem a execução parada pode continuar, e em que modos.
    pub resume: &'a [(AgentProfile, Vec<AfterRecipient>)],
    /// O agente chamado com @ e o que vale quando o texto não diz o que vem depois dele.
    pub mention: Option<(&'a AgentProfile, &'a RouteChoice)>,
    /// O fim da conversa, para entender referências como "isso" ou "de novo".
    pub history: &'a [Message],
    /// Nome de quem escreveu cada resposta de agente.
    pub agent_name: &'a (dyn Fn(&str) -> Option<String> + Sync),
}

impl RouteInput<'_> {
    /// As opções válidas para conferir a resposta.
    pub fn options(&self) -> RouteOptions {
        RouteOptions {
            request_agent_ids: self.request_agents.iter().map(|agent| agent.id.clone()).collect(),
            resume: self.resume.iter().map(|(agent, modes)| (agent.id.clone(), modes.clone())).collect(),
            mentioned_agent_id: self.mention.map(|(agent, _)| agent.id.clone()),
        }
    }
}

/// Pede a escolha ao LLM do Orquestrador e a valida. Erro: sem resposta no prazo, fora do formato ou fora do menu.
pub async fn decide_route(
    provider: &dyn LlmProvider,
    model: String,
    effort: Option<Effort>,
    input: &RouteInput<'_>,
    cancel: &CancelSignal,
) -> Result<RouteDecision, String> {
    let request = ChatRequest {
        model,
        system_prompt: Some(router_instruction()),
        messages: vec![PromptMessage::text(Role::User, route_prompt(input))],
        tools: None,
        effort,
        workspace: AgentWorkspace::default(),
    };
    let sink = CollectingSink::default();
    match tokio::time::timeout(ROUTE_TIMEOUT, provider.stream_chat(request, &sink, cancel)).await {
        Ok(Ok(_)) if cancel.is_cancelled() => Err(tr("Escolha automática cancelada.", "Automatic choice cancelled.").into()),
        Ok(Ok(_)) => parse_decision(&sink.text(), &input.options()),
        Ok(Err(error)) => Err(error),
        Err(_) => {
            cancel.cancel();
            Err(match locale() {
                Locale::PtBr => format!("O LLM do Orquestrador não respondeu em {} s: nada foi executado.", ROUTE_TIMEOUT.as_secs()),
                Locale::En => format!("The Orchestrator LLM didn't answer in {} s: nothing was run.", ROUTE_TIMEOUT.as_secs()),
            })
        }
    }
}

fn router_instruction() -> String {
    format!("{}\n{}", tr(ROUTER_HEADING, ROUTER_HEADING_EN), tr(ROUTER_INSTRUCTION_PT_BR, ROUTER_INSTRUCTION_EN))
}

/// O pedido ao roteador: a fila, os agentes (id, papel e descrição curta), a continuação possível, o fim da conversa e o
/// pedido.
fn route_prompt(input: &RouteInput) -> String {
    let agent_line = |agent: &AgentProfile| {
        let role = serde_json::to_value(agent.role).ok().and_then(|role| role.as_str().map(str::to_string)).unwrap_or_default();
        format!("- agentId \"{}\" · {} ({role}): {}", agent.id, agent.name, clip(&agent.description, DESCRIPTION_CHARS))
    };
    let mut sections = vec![format!("{} \"{}\"", tr("Fila:", "Queue:"), input.queue_name)];
    if input.request_agents.is_empty() {
        sections.push(tr("Pedido novo: não disponível agora.", "New request: not available now.").into());
    } else {
        let agents: Vec<String> = input.request_agents.iter().map(agent_line).collect();
        sections.push(format!("{}\n{}", tr("Agentes de um pedido novo, na ordem:", "Agents of a new request, in order:"), agents.join("\n")));
    }
    if !input.resume.is_empty() {
        let resume: Vec<String> = input
            .resume
            .iter()
            .map(|(agent, modes)| {
                let modes: Vec<String> = modes.iter().filter_map(|mode| serde_json::to_value(mode).ok()?.as_str().map(str::to_string)).collect();
                format!("{} · after: {}", agent_line(agent), modes.join(", "))
            })
            .collect();
        sections.push(format!(
            "{}\n{}",
            tr("A execução anterior parou; dá para continuar com:", "The previous run stopped; it can continue with:"),
            resume.join("\n")
        ));
    }
    if let Some((agent, default)) = input.mention {
        let default = serde_json::to_string(default).unwrap_or_default();
        sections.push(match locale() {
            Locale::PtBr => format!(
                "O usuário chamou com @: agentId \"{}\" ({}). É ele quem atende: responda onlyAgent, fromAgent ou resume com esse \
                 agentId, sem clarify. O texto do pedido decide só o que vem depois dele; se não disser nada sobre isso, responda {default} \
                 (com readOnly true se for só consulta e kind não for resume).",
                agent.id, agent.name
            ),
            Locale::En => format!(
                "The user called with @: agentId \"{}\" ({}). They handle it: reply onlyAgent, fromAgent or resume with that agentId, \
                 never clarify. The request text decides only what comes after them; if it says nothing about that, reply {default} (with \
                 readOnly true if it is only a question and kind isn't resume).",
                agent.id, agent.name
            ),
        });
    }
    let recent: Vec<String> = input
        .history
        .iter()
        .rev()
        .take(RECENT_MESSAGES)
        .rev()
        .filter(|message| !message.content.trim().is_empty())
        .map(|message| {
            let author = match (&message.role, message.agent_id.as_deref()) {
                (Role::User, _) => tr("Usuário", "User").to_string(),
                (Role::Assistant, Some(id)) => (input.agent_name)(id).unwrap_or_else(|| id.to_string()),
                (Role::Assistant, None) => tr("Assistente", "Assistant").to_string(),
            };
            format!("[{author}] {}", clip(&message.content, MESSAGE_CHARS))
        })
        .collect();
    if !recent.is_empty() {
        sections.push(format!("{}\n{}", tr("Fim da conversa:", "End of the conversation:"), recent.join("\n")));
    }
    sections.push(format!("{}\n{}", tr("Pedido:", "Request:"), input.content.trim()));
    sections.join("\n\n")
}

fn clip(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(max_chars) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::seed::default_agents;
    use crate::domain::routing::RouteKind;

    #[test]
    fn the_prompt_lists_the_agents_the_continuation_and_the_request() {
        let agents = default_agents();
        let request: Vec<AgentProfile> = agents.iter().filter(|a| ["planner", "tester"].contains(&a.id.as_str())).cloned().collect();
        let reviewer = agents.iter().find(|a| a.id == "reviewer").unwrap().clone();
        let resume = [(reviewer, vec![AfterRecipient::ReturnToPrevious])];
        let names = |_: &str| Some("Testador".to_string());
        let mut reply = Message::user("Os testes passaram".into());
        reply.role = Role::Assistant;
        reply.agent_id = Some("tester".into());
        let history = [reply];
        let input = RouteInput {
            content: "rode os testes de novo",
            queue_name: "Padrão",
            request_agents: &request,
            resume: &resume,
            mention: None,
            history: &history,
            agent_name: &names,
        };
        let prompt = route_prompt(&input);
        assert!(prompt.contains("- agentId \"planner\"") && prompt.contains("- agentId \"tester\""), "{prompt}");
        assert!(prompt.contains("agentId \"reviewer\"") && prompt.contains("after: returnToPrevious"), "{prompt}");
        assert!(prompt.contains("[Testador] Os testes passaram") && prompt.ends_with("rode os testes de novo"), "{prompt}");
        assert_eq!(input.options().request_agent_ids, ["planner", "tester"]);

        // Chamado com @: o agente é fixo, e o padrão vai junto para quando o texto não diz o que vem depois.
        let default = RouteChoice::normalized(RouteKind::OnlyAgent, Some("tester".into()), None, false);
        let input = RouteInput { mention: Some((&request[1], &default)), ..input };
        let prompt = route_prompt(&input);
        assert!(prompt.contains("chamou com @: agentId \"tester\"") && prompt.contains("\"kind\":\"onlyAgent\""), "{prompt}");
        assert_eq!(input.options().mentioned_agent_id.as_deref(), Some("tester"));
    }
}
