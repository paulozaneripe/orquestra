//! "Quando der errado": o LLM do Orquestrador lê por que um agente reprovou ou bloqueou e decide quem refaz, ou pede o
//! usuário. É uma chamada curta, sem ferramentas nem pasta de trabalho (como a escolha automática); a resposta é um JSON
//! validado em `domain::recovery`.
use std::time::Duration;

use crate::application::collecting_sink::CollectingSink;
use crate::application::ports::{AgentWorkspace, CancelSignal, ChatRequest, LlmProvider, PromptMessage};
use crate::domain::agent::AgentProfile;
use crate::domain::conversation::{Message, Role};
use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::recovery::{parse_recovery, RecoveryDecision, Trouble};

/// Abre a instrução da decisão: o provedor de demonstração a reconhece para responder no formato.
pub const RECOVERY_HEADING: &str = "[Recuperação do Orquestra]";
pub const RECOVERY_HEADING_EN: &str = "[Orquestra recovery]";

/// A decisão não pode segurar a fila: sem resposta nesse prazo, a fila espera o usuário.
const RECOVERY_TIMEOUT: Duration = Duration::from_secs(30);
/// O Orquestrador só precisa do relato e das últimas vezes da execução, cortados.
const RECENT_MESSAGES: usize = 6;
const REPORT_CHARS: usize = 2000;
const MESSAGE_CHARS: usize = 600;
const DESCRIPTION_CHARS: usize = 240;

const RECOVERY_INSTRUCTION_PT_BR: &str = "Você é o Orquestrador de uma fila de agentes de IA. Um agente reprovou o trabalho ou \
encontrou um bloqueio, e você decide quem refaz. Responda só com um objeto JSON, sem texto em volta, com uma destas opções:
- {\"kind\":\"sendTo\",\"agentId\":\"...\",\"reason\":\"...\"}: quem refaz (numa reprovação) ou resolve (num bloqueio). Use só \
os agentId listados como possíveis.
- {\"kind\":\"askUser\",\"reason\":\"...\"}: a fila para e espera o usuário.
Como decidir: leia o motivo. Erro de implementação, teste que falhou ou detalhe de código vai ao Desenvolvedor. Plano, \
arquitetura, requisito ou escopo errado vai ao Planejador. Se as voltas anteriores repetem o mesmo problema sem avançar, ou \
se falta uma decisão que só o usuário pode tomar (uma regra de negócio, uma escolha entre caminhos), peça o usuário. \
\"reason\" é uma frase curta, no idioma do usuário, dizendo o porquê.";
const RECOVERY_INSTRUCTION_EN: &str = "You are the Orchestrator of a queue of AI agents. An agent rejected the work or found a \
blocker, and you decide who redoes it. Reply only with a JSON object, with no text around it, with one of these options:
- {\"kind\":\"sendTo\",\"agentId\":\"...\",\"reason\":\"...\"}: who redoes the work (on a rejection) or resolves it (on a \
blocker). Use only the agentIds listed as possible.
- {\"kind\":\"askUser\",\"reason\":\"...\"}: the queue stops and waits for the user.
How to decide: read the reason. An implementation bug, a failing test or a code detail goes to the Developer. A wrong plan, \
architecture, requirement or scope goes to the Planner. If the previous rounds repeat the same problem without progress, or a \
decision only the user can make is missing (a business rule, a choice between paths), ask the user. \"reason\" is a short \
sentence, in the user's language, saying why.";

/// O que o Orquestrador considera: o que deu errado, com quem, quem pode receber o trabalho e as voltas já usadas.
pub struct RecoveryInput<'a> {
    pub trouble: Trouble,
    /// Quem reprovou ou bloqueou.
    pub agent: &'a AgentProfile,
    /// A mensagem com a reprovação ou o bloqueio.
    pub report: &'a str,
    /// Quem pode receber o trabalho, na ordem da fila.
    pub candidates: &'a [AgentProfile],
    /// Voltas já dadas nesta execução.
    pub rejection_rounds: u8,
    pub blocker_rounds: u8,
    /// O pedido do usuário que começou a execução.
    pub request: &'a str,
    /// As mensagens desta execução, para ver se as voltas avançam.
    pub history: &'a [Message],
    /// Nome de quem escreveu cada resposta de agente.
    pub agent_name: &'a (dyn Fn(&str) -> Option<String> + Sync),
}

impl RecoveryInput<'_> {
    fn candidate_ids(&self) -> Vec<String> {
        self.candidates.iter().map(|agent| agent.id.clone()).collect()
    }
}

/// Pede a decisão ao LLM do Orquestrador e a valida. Erro: sem resposta no prazo, fora do formato ou fora das opções.
pub async fn decide_recovery(
    provider: &dyn LlmProvider,
    model: String,
    effort: Option<Effort>,
    input: &RecoveryInput<'_>,
    cancel: &CancelSignal,
) -> Result<RecoveryDecision, String> {
    let request = ChatRequest {
        model,
        system_prompt: Some(format!("{}\n{}", tr(RECOVERY_HEADING, RECOVERY_HEADING_EN), tr(RECOVERY_INSTRUCTION_PT_BR, RECOVERY_INSTRUCTION_EN))),
        messages: vec![PromptMessage::text(Role::User, recovery_prompt(input))],
        tools: None,
        effort,
        workspace: AgentWorkspace::default(),
    };
    let sink = CollectingSink::default();
    // Um sinal próprio: o prazo esgotado para só esta chamada, não a execução.
    let call = CancelSignal::default();
    let reply = tokio::select! {
        reply = tokio::time::timeout(RECOVERY_TIMEOUT, provider.stream_chat(request, &sink, &call)) => reply,
        _ = cancel.cancelled() => {
            call.cancel();
            return Err(tr("Decisão do Orquestrador cancelada.", "Orchestrator decision cancelled.").into());
        }
    };
    match reply {
        Ok(Ok(_)) => parse_recovery(&sink.text(), &input.candidate_ids()),
        Ok(Err(error)) => Err(error),
        Err(_) => {
            call.cancel();
            Err(match locale() {
                Locale::PtBr => format!("O LLM do Orquestrador não respondeu em {} s.", RECOVERY_TIMEOUT.as_secs()),
                Locale::En => format!("The Orchestrator LLM didn't answer in {} s.", RECOVERY_TIMEOUT.as_secs()),
            })
        }
    }
}

/// O pedido ao Orquestrador: o que deu errado, o relato, as voltas, quem pode receber, as últimas vezes e o pedido.
fn recovery_prompt(input: &RecoveryInput) -> String {
    let agent_line = |agent: &AgentProfile| {
        let role = serde_json::to_value(agent.role).ok().and_then(|role| role.as_str().map(str::to_string)).unwrap_or_default();
        format!("- agentId \"{}\" · {} ({role}): {}", agent.id, agent.name, clip(&agent.description, DESCRIPTION_CHARS))
    };
    let what = match (input.trouble, locale()) {
        (Trouble::Rejected, Locale::PtBr) => format!("{} reprovou o trabalho.", input.agent.name),
        (Trouble::Rejected, Locale::En) => format!("{} rejected the work.", input.agent.name),
        (Trouble::Blocked, Locale::PtBr) => format!("{} encontrou um bloqueio.", input.agent.name),
        (Trouble::Blocked, Locale::En) => format!("{} found a blocker.", input.agent.name),
    };
    let rounds = match locale() {
        Locale::PtBr => format!("Voltas já dadas nesta execução: {} de reprovação e {} de bloqueio.", input.rejection_rounds, input.blocker_rounds),
        Locale::En => format!("Rounds so far in this run: {} of rejection and {} of blocker.", input.rejection_rounds, input.blocker_rounds),
    };
    let candidates: Vec<String> = input.candidates.iter().map(agent_line).collect();
    let mut sections = vec![
        what,
        format!("{}\n{}", tr("Relato:", "Report:"), clip(input.report, REPORT_CHARS)),
        rounds,
        format!("{}\n{}", tr("Quem pode receber o trabalho, na ordem da fila:", "Who can take the work, in queue order:"), candidates.join("\n")),
    ];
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
        sections.push(format!("{}\n{}", tr("Últimas vezes desta execução:", "Latest turns of this run:"), recent.join("\n")));
    }
    sections.push(format!("{}\n{}", tr("Pedido:", "Request:"), input.request.trim()));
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

    #[test]
    fn the_prompt_has_the_report_the_rounds_the_candidates_and_the_request() {
        let agents = default_agents();
        let find = |id: &str| agents.iter().find(|a| a.id == id).unwrap().clone();
        let candidates = [find("planner"), find("developer"), find("tester")];
        let reviewer = find("reviewer");
        let names = |_: &str| Some("Revisor".to_string());
        let input = RecoveryInput {
            trouble: Trouble::Rejected,
            agent: &reviewer,
            report: "A arquitetura não separa as camadas.",
            candidates: &candidates,
            rejection_rounds: 1,
            blocker_rounds: 0,
            request: "Crie o cadastro de clientes",
            history: &[],
            agent_name: &names,
        };
        let prompt = recovery_prompt(&input);
        assert!(prompt.starts_with("Revisor reprovou o trabalho."), "{prompt}");
        assert!(prompt.contains("A arquitetura não separa as camadas."), "{prompt}");
        assert!(prompt.contains("1 de reprovação e 0 de bloqueio"), "{prompt}");
        assert!(prompt.contains("- agentId \"planner\"") && !prompt.contains("- agentId \"reviewer\""), "{prompt}");
        assert!(prompt.ends_with("Crie o cadastro de clientes"), "{prompt}");
        assert_eq!(input.candidate_ids(), ["planner", "developer", "tester"]);
    }

    /// LLM real: o modelo pequeno do Claude Code (a assinatura do usuário), com esforço baixo. Rodar à mão, com a pasta de
    /// dados do app (onde fica o login do Claude Code do Orquestra) em `ORQUESTRA_DATA_DIR`:
    /// `cargo test real_small_model -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "chama o LLM real (Claude Code, modelo pequeno, esforço baixo)"]
    async fn a_real_small_model_sends_the_architecture_to_the_planner_and_a_failing_test_to_the_developer() {
        use crate::adapters::outbound::providers::claude_code::ClaudeCodeProvider;
        let data_dir = std::env::var_os("ORQUESTRA_DATA_DIR").map(std::path::PathBuf::from).expect("ORQUESTRA_DATA_DIR com o login");
        let provider = ClaudeCodeProvider::new(&data_dir);
        let model = provider.utility_models().into_iter().next().expect("o Claude Code tem um modelo pequeno");
        let agents = default_agents();
        let find = |id: &str| agents.iter().find(|a| a.id == id).unwrap().clone();
        let candidates = [find("planner"), find("developer"), find("tester")];
        let (reviewer, tester) = (find("reviewer"), find("tester"));
        let names = |id: &str| agents.iter().find(|a| a.id == id).map(|a| a.name.clone());
        let decide = |agent: AgentProfile, report: &'static str| {
            let (model, provider, candidates, names) = (model.clone(), &provider, &candidates, &names);
            async move {
                let input = RecoveryInput {
                    trouble: Trouble::Rejected,
                    agent: &agent,
                    report,
                    candidates,
                    rejection_rounds: 0,
                    blocker_rounds: 0,
                    request: "Crie o cadastro de clientes com validação de CPF",
                    history: &[],
                    agent_name: names,
                };
                let started = std::time::Instant::now();
                let decision = decide_recovery(provider, model, Some(Effort::low()), &input, &CancelSignal::default()).await;
                println!("{:?} em {:?}", decision, started.elapsed());
                decision
            }
        };
        let architecture = decide(
            reviewer,
            "A arquitetura escolhida no plano mistura a regra de negócio com o acesso ao banco no controlador; o plano precisa \
             separar as camadas antes de seguir. VEREDITO: REPROVADO",
        )
        .await;
        assert!(matches!(architecture, Ok(RecoveryDecision::SendTo { ref agent_id, .. }) if agent_id == "planner"), "{architecture:?}");
        let failing_test = decide(
            tester,
            "O teste validaCpf_comDigitosRepetidos falhou: a função aceita 111.111.111-11 como válido. VEREDITO: REPROVADO",
        )
        .await;
        assert!(matches!(failing_test, Ok(RecoveryDecision::SendTo { ref agent_id, .. }) if agent_id == "developer"), "{failing_test:?}");
    }
}
