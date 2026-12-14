//! Teste de conexão de um provedor de LLM: um pedido real e curto ao modelo mais barato da conta, como o teste SSH faz
//! com o GitLab. Confirma o que a situação do login não garante sozinha (assinatura ativa, limite de uso, rede).
use std::time::{Duration, Instant};

use crate::application::collecting_sink::CollectingSink;
use crate::application::ports::{AgentWorkspace, CancelSignal, ChatRequest, LlmProvider, PromptMessage};
use crate::domain::conversation::Role;
use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};

fn ping_instruction() -> &'static str {
    tr("Isto é um teste de conexão. Responda só com a palavra OK.", "This is a connection test. Reply only with the word OK.")
}

fn ping_message() -> &'static str {
    tr("Teste de conexão", "Connection test")
}
/// Sem resposta nesse prazo o teste falha (a CLI pode ter travado).
const PING_TIMEOUT: Duration = Duration::from_secs(90);

/// Pede uma resposta mínima ao modelo auxiliar do provedor. Devolve a frase do resultado para a tela.
pub async fn test_connection(provider: &dyn LlmProvider) -> Result<String, String> {
    let info = provider.info();
    let first_model = info.models.first().ok_or_else(|| match locale() {
        Locale::PtBr => format!("{} não tem modelos disponíveis.", info.name),
        Locale::En => format!("{} has no models available.", info.name),
    })?;
    let model_id = provider.utility_model(&first_model.id).unwrap_or_else(|| first_model.id.clone());
    let model_name = info.models.iter().find(|m| m.id == model_id).map_or_else(|| model_id.clone(), |m| m.name.clone());
    let request = ChatRequest {
        model: model_id,
        system_prompt: Some(ping_instruction().into()),
        messages: vec![PromptMessage::text(Role::User, ping_message())],
        tools: None,
        effort: Some(Effort::low()),
        workspace: AgentWorkspace::default(),
    };
    let (sink, cancel, started) = (CollectingSink::default(), CancelSignal::default(), Instant::now());
    match tokio::time::timeout(PING_TIMEOUT, provider.stream_chat(request, &sink, &cancel)).await {
        Err(_) => {
            cancel.cancel();
            let timeout = PING_TIMEOUT.as_secs();
            Err(match locale() {
                Locale::PtBr => format!("{model_name} não respondeu em {timeout} s."),
                Locale::En => format!("{model_name} did not reply within {timeout} s."),
            })
        }
        Ok(Err(error)) => Err(error),
        Ok(Ok(_)) if sink.text().trim().is_empty() => Err(match locale() {
            Locale::PtBr => format!("{model_name} respondeu sem texto."),
            Locale::En => format!("{model_name} replied without text."),
        }),
        Ok(Ok(_)) => {
            let elapsed = seconds(started.elapsed());
            Ok(match locale() {
                Locale::PtBr => format!("Conexão OK: {model_name} respondeu em {elapsed}."),
                Locale::En => format!("Connection OK: {model_name} replied in {elapsed}."),
            })
        }
    }
}

/// "4,2 s" em português, "4.2 s" em inglês.
/// Duração com uma casa decimal, na vírgula ou no ponto do idioma ("4,2 s").
pub fn seconds(elapsed: Duration) -> String {
    let formatted = format!("{:.1} s", elapsed.as_secs_f64());
    match locale() {
        Locale::PtBr => formatted.replace('.', ","),
        Locale::En => formatted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_use_a_decimal_comma() {
        assert_eq!(seconds(Duration::from_millis(4_230)), "4,2 s");
        assert_eq!(crate::domain::locale::with_locale(Locale::En, || seconds(Duration::from_millis(4_230))), "4.2 s");
    }
}
