//! Título da conversa gerado por um LLM: um resumo curto das informações-chave, pedido em segundo plano
//! quando a conversa já tem assunto. Enquanto isso, vale o título provisório (primeira linha do usuário).
use std::time::Duration;

use crate::application::collecting_sink::CollectingSink;
use crate::application::ports::{AgentWorkspace, CancelSignal, ChatRequest, LlmProvider, PromptMessage};
use crate::domain::conversation::{Message, MessageStatus, Role};
use crate::domain::locale::tr;

/// Resposta do modelo quando a conversa ainda não tem assunto claro (ex.: só um cumprimento), em português e em inglês.
/// A instrução pede a do idioma em uso; o leitor aceita as duas.
const NO_SUBJECT_MARKERS: [&str; 2] = ["SEM_ASSUNTO", "NO_SUBJECT"];

const TITLE_INSTRUCTION_PT_BR: &str = "Você dá títulos a conversas. Leia a conversa e responda só com um título de 3 a 6 palavras \
que resuma o assunto central e as informações-chave (tecnologia, sistema, objetivo). Escreva no idioma da conversa, \
sem aspas, sem ponto final, sem emoji e sem prefixo como \"Título:\". Se a conversa ainda não tiver um assunto claro \
(por exemplo, só um cumprimento ou um teste), responda exatamente SEM_ASSUNTO.";
const TITLE_INSTRUCTION_EN: &str = "You give titles to conversations. Read the conversation and reply only with a title of 3 to 6 \
words that sums up the central subject and the key information (technology, system, goal). Write in the language of the \
conversation, without quotes, without a final period, without emoji and without a prefix like \"Title:\". If the conversation \
doesn't have a clear subject yet (for example, just a greeting or a test), reply exactly NO_SUBJECT.";

fn title_instruction() -> &'static str {
    tr(TITLE_INSTRUCTION_PT_BR, TITLE_INSTRUCTION_EN)
}

/// Cada mensagem entra cortada e a conversa toda tem teto: o título só precisa do começo.
const MESSAGE_CHARS: usize = 1_500;
const TRANSCRIPT_CHARS: usize = 6_000;
/// Um título não pode prender recursos: sem resposta nesse prazo, fica o provisório.
const TITLE_TIMEOUT: Duration = Duration::from_secs(45);
/// Acima disso a resposta não é um título (o modelo ignorou a instrução).
const MAX_RAW_TITLE_CHARS: usize = 90;

/// Pede o título ao modelo. `Ok(None)` = ainda sem assunto (tentar de novo numa próxima resposta).
pub async fn generate_title(provider: &dyn LlmProvider, model: String, messages: &[Message]) -> Result<Option<String>, String> {
    let request = title_request(model, messages);
    let sink = CollectingSink::default();
    let cancel = CancelSignal::default();
    match tokio::time::timeout(TITLE_TIMEOUT, provider.stream_chat(request, &sink, &cancel)).await {
        Ok(outcome) => outcome.map(|_| parse_title(&sink.text())),
        Err(_) => {
            cancel.cancel();
            Err(format!("sem resposta em {}s", TITLE_TIMEOUT.as_secs()))
        }
    }
}

fn title_request(model: String, messages: &[Message]) -> ChatRequest {
    ChatRequest {
        model,
        system_prompt: Some(title_instruction().into()),
        messages: vec![PromptMessage::text(Role::User, format!("{}\n\n{}", tr("Conversa:", "Conversation:"), transcript(messages)))],
        tools: None,
        // Tarefa curta no modelo barato: o padrão do provedor basta.
        effort: None,
        workspace: AgentWorkspace::default(),
    }
}

/// Mensagens concluídas, em texto corrido e com tamanho limitado.
fn transcript(messages: &[Message]) -> String {
    let mut text = String::new();
    for message in messages.iter().filter(|m| m.status == MessageStatus::Complete && !m.content.trim().is_empty()) {
        let speaker = match message.role {
            Role::User => tr("Usuário", "User"),
            Role::Assistant => tr("Assistente", "Assistant"),
        };
        let entry = format!("{speaker}: {}\n\n", clip(message.content.trim(), MESSAGE_CHARS));
        if text.chars().count() + entry.chars().count() > TRANSCRIPT_CHARS {
            break;
        }
        text.push_str(&entry);
    }
    text.trim_end().to_string()
}

fn clip(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.into();
    }
    format!("{}…", text.chars().take(max_chars).collect::<String>())
}

/// Limpa o que o modelo devolveu: primeira linha, sem prefixo, aspas, marcação nem pontuação final.
fn parse_title(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let upper = line.to_uppercase();
    if NO_SUBJECT_MARKERS.iter().any(|marker| upper.contains(marker)) {
        return None;
    }
    let without_prefix = ["título:", "titulo:", "title:"]
        .iter()
        .find_map(|prefix| line.get(..prefix.len()).filter(|head| head.eq_ignore_ascii_case(prefix)).map(|_| &line[prefix.len()..]))
        .unwrap_or(line);
    let is_markup = |c: char| c.is_whitespace() || "\"'“”‘’`*#_".contains(c);
    // No fim, aspas e pontuação aparecem em qualquer ordem ("Título".): limpa as duas juntas.
    let title = without_prefix.trim_start_matches(is_markup).trim_end_matches(|c: char| is_markup(c) || ".;:!".contains(c));
    let length = title.chars().count();
    (length >= 2 && length <= MAX_RAW_TITLE_CHARS).then(|| title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_what_the_model_returns() {
        assert_eq!(parse_title("Integração MCP com GitLab").as_deref(), Some("Integração MCP com GitLab"));
        assert_eq!(parse_title("Título: \"Plano de migração\".").as_deref(), Some("Plano de migração"));
        assert_eq!(parse_title("**Cache com Redis**\n\nexplicação extra").as_deref(), Some("Cache com Redis"));
        assert_eq!(parse_title("  SEM_ASSUNTO  "), None);
        assert_eq!(parse_title("sem_assunto."), None);
        assert_eq!(parse_title(""), None);
        assert_eq!(parse_title("NO_SUBJECT"), None, "o marcador em inglês vale em qualquer idioma");
        assert_eq!(parse_title("Title: \"Redis cache\".").as_deref(), Some("Redis cache"));
        assert_eq!(parse_title(&"palavra ".repeat(30)), None, "não é um título");
    }

    #[test]
    fn transcript_keeps_only_finished_messages_and_is_limited() {
        let mut failed = Message::assistant_placeholder("p", "m");
        failed.content = "erro parcial".into();
        failed.status = MessageStatus::Error;
        let mut reply = Message::assistant_placeholder("p", "m");
        reply.content = "x".repeat(MESSAGE_CHARS + 50);
        reply.status = MessageStatus::Complete;
        let text = transcript(&[Message::user("Como integrar o MCP?".into()), failed, reply]);
        assert!(text.starts_with("Usuário: Como integrar o MCP?\n\nAssistente: xxx"));
        assert!(!text.contains("erro parcial"));
        assert!(text.ends_with('…'));

        let in_english = crate::domain::locale::with_locale(crate::domain::locale::Locale::En, || {
            let request = title_request("m".into(), &[Message::user("How to integrate MCP?".into())]);
            (request.system_prompt.unwrap(), format!("{:?}", request.messages))
        });
        assert!(in_english.0.contains("reply exactly NO_SUBJECT") && in_english.1.contains("Conversation:\\n\\nUser: How to integrate MCP?"));

        let many: Vec<Message> = (0..20).map(|_| Message::user("y".repeat(MESSAGE_CHARS))).collect();
        assert!(transcript(&many).chars().count() <= TRANSCRIPT_CHARS);
    }
}
