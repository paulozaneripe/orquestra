//! Histórico enviado ao modelo: o texto de cada mensagem e os arquivos anexados, no formato que o provedor lê.
use std::collections::BTreeMap;

use crate::application::ports::{Binary, ContentBlock, LlmProvider, PromptMessage};
use crate::domain::attachment::{AttachmentInfo, AttachmentKind};
use crate::domain::conversation::{Message, MessageStatus};
use crate::domain::locale::{locale, Locale};

/// Ids dos anexos de todas as mensagens (o conteúdo é lido de uma vez para montar o pedido).
pub fn attachment_ids(messages: &[Message]) -> Vec<String> {
    messages.iter().flat_map(|m| m.attachments.iter().map(|a| a.id.clone())).collect()
}

/// Mensagens com conteúdo, sem as respostas que falharam (a API recusa turnos vazios). Os anexos vêm antes do texto,
/// como as APIs recomendam. Só o texto das respostas é reenviado: o raciocínio interno de turnos anteriores fica de fora.
pub fn prompt_history(messages: &[Message], contents: &BTreeMap<String, Binary>, provider: &dyn LlmProvider) -> Vec<PromptMessage> {
    messages
        .iter()
        .filter(|m| m.status != MessageStatus::Error && (!m.content.trim().is_empty() || !m.attachments.is_empty()))
        .map(|m| {
            let mut content: Vec<ContentBlock> = m.attachments.iter().map(|a| attachment_block(a, contents.get(&a.id), provider)).collect();
            if !m.content.trim().is_empty() {
                content.push(ContentBlock::Text(m.content.clone()));
            }
            PromptMessage { role: m.role, content }
        })
        .collect()
}

/// Um anexo que o provedor não lê (a conversa trocou de provedor) vira um aviso em texto: o modelo sabe que ele existia.
pub(crate) fn attachment_block(attachment: &AttachmentInfo, data: Option<&Binary>, provider: &dyn LlmProvider) -> ContentBlock {
    let name = &attachment.name;
    let Some(data) = data else {
        return ContentBlock::Text(match locale() {
            Locale::PtBr => format!("[Anexo \"{name}\" indisponível.]"),
            Locale::En => format!("[Attachment \"{name}\" unavailable.]"),
        });
    };
    if !provider.accepts_attachment(attachment.kind) {
        let kind = attachment.kind.label();
        return ContentBlock::Text(match locale() {
            Locale::PtBr => format!("[Anexo \"{name}\" ({kind}) omitido: este provedor não lê esse tipo de arquivo.]"),
            Locale::En => format!("[Attachment \"{name}\" ({kind}) omitted: this provider can't read this file type.]"),
        });
    }
    match attachment.kind {
        AttachmentKind::Image => ContentBlock::Image { media_type: attachment.media_type.clone(), data: data.clone() },
        AttachmentKind::Pdf => ContentBlock::Document { name: name.clone(), media_type: attachment.media_type.clone(), data: data.clone() },
        AttachmentKind::Text => {
            let text = String::from_utf8_lossy(&data.0);
            ContentBlock::Text(match locale() {
                Locale::PtBr => format!("<arquivo nome=\"{name}\">\n{text}\n</arquivo>"),
                Locale::En => format!("<file name=\"{name}\">\n{text}\n</file>"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::application::ports::{CancelSignal, ChatOutcome, ChatRequest, TokenSink};
    use crate::domain::conversation::Role;

    /// Provedor de teste que lê imagens ou só texto.
    struct Reader {
        images: bool,
    }

    #[async_trait::async_trait]
    impl LlmProvider for Reader {
        fn id(&self) -> &str {
            "leitor"
        }
        fn info(&self) -> crate::domain::provider::ProviderInfo {
            unimplemented!()
        }
        fn accepts_attachment(&self, kind: AttachmentKind) -> bool {
            kind == AttachmentKind::Text || (self.images && kind == AttachmentKind::Image)
        }
        async fn stream_chat(&self, _: ChatRequest, _: &dyn TokenSink, _: &CancelSignal) -> Result<ChatOutcome, String> {
            unimplemented!()
        }
    }

    fn attachment(id: &str, name: &str, kind: AttachmentKind) -> AttachmentInfo {
        AttachmentInfo { id: id.into(), name: name.into(), media_type: "image/png".into(), size_bytes: 3, kind }
    }

    #[test]
    fn skips_failed_and_empty_replies() {
        let mut failed = Message::assistant_placeholder("anthropic", "claude-opus-5-5");
        failed.status = MessageStatus::Error;
        failed.content = "parcial".into();
        let mut cancelled_empty = Message::assistant_placeholder("anthropic", "claude-opus-5-5");
        cancelled_empty.status = MessageStatus::Cancelled;
        let messages = [Message::user("oi".into()), failed, cancelled_empty, Message::user("de novo".into())];
        let history = prompt_history(&messages, &BTreeMap::new(), &Reader { images: false });
        assert_eq!(history, vec![PromptMessage::text(Role::User, "oi"), PromptMessage::text(Role::User, "de novo")]);
    }

    #[test]
    fn attachments_come_before_the_text_in_the_format_the_provider_reads() {
        let message = Message::user("o que tem aqui?".into()).with_attachments(vec![
            attachment("i", "tela.png", AttachmentKind::Image),
            attachment("t", "main.rs", AttachmentKind::Text),
        ]);
        let contents = BTreeMap::from([
            ("i".to_string(), Binary(Arc::from(&b"png"[..]))),
            ("t".to_string(), Binary(Arc::from("fn main() {}".as_bytes()))),
        ]);
        assert_eq!(attachment_ids(std::slice::from_ref(&message)), vec!["i", "t"]);

        let with_images = prompt_history(std::slice::from_ref(&message), &contents, &Reader { images: true });
        assert!(matches!(&with_images[0].content[0], ContentBlock::Image { media_type, .. } if media_type == "image/png"));
        assert_eq!(with_images[0].content[1], ContentBlock::Text("<arquivo nome=\"main.rs\">\nfn main() {}\n</arquivo>".into()));
        assert_eq!(with_images[0].content[2], ContentBlock::Text("o que tem aqui?".into()));

        let text_only = prompt_history(std::slice::from_ref(&message), &contents, &Reader { images: false });
        assert!(matches!(&text_only[0].content[0], ContentBlock::Text(note) if note.contains("tela.png") && note.contains("omitido")));

        let in_english = crate::domain::locale::with_locale(Locale::En, || prompt_history(std::slice::from_ref(&message), &contents, &Reader { images: false }));
        assert!(matches!(&in_english[0].content[0], ContentBlock::Text(note) if note.contains("tela.png") && note.contains("omitted")));
        assert_eq!(in_english[0].content[1], ContentBlock::Text("<file name=\"main.rs\">\nfn main() {}\n</file>".into()));
    }
}
