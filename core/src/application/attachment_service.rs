//! Caso de uso dos anexos: recebe o arquivo da interface, reconhece pelo conteúdo e guarda como pendente até o envio.
//! A interface manda só o que o usuário escolheu, arrastou ou colou: o núcleo nunca lê caminhos de arquivo indicados por ela.
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Serialize;

use crate::application::error::AppError;
use crate::application::ports::AttachmentStore;
use crate::domain::attachment::{
    classify, clean_name, format_size, AttachmentInfo, MAX_ATTACHMENTS_PER_MESSAGE, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENT_BYTES_PER_MESSAGE,
    MAX_IMAGE_BYTES, MAX_PDF_BYTES, MAX_TEXT_BYTES,
};
use crate::domain::locale::{locale, tr, Locale};

/// Limites que a interface usa para avisar antes de ler o arquivo (a regra continua aqui no núcleo).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentLimits {
    pub max_file_bytes: u64,
    pub max_image_bytes: u64,
    pub max_pdf_bytes: u64,
    pub max_text_bytes: u64,
    pub max_per_message: usize,
    pub max_bytes_per_message: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentContent {
    #[serde(flatten)]
    pub info: AttachmentInfo,
    pub data_base64: String,
}

pub struct AttachmentService {
    store: Arc<dyn AttachmentStore>,
}

impl AttachmentService {
    pub fn new(store: Arc<dyn AttachmentStore>) -> Self {
        Self { store }
    }

    pub fn limits(&self) -> AttachmentLimits {
        AttachmentLimits {
            max_file_bytes: MAX_ATTACHMENT_BYTES,
            max_image_bytes: MAX_IMAGE_BYTES,
            max_pdf_bytes: MAX_PDF_BYTES,
            max_text_bytes: MAX_TEXT_BYTES,
            max_per_message: MAX_ATTACHMENTS_PER_MESSAGE,
            max_bytes_per_message: MAX_ATTACHMENT_BYTES_PER_MESSAGE,
        }
    }

    /// Guarda o arquivo como pendente e devolve os dados dele; o envio da mensagem é que o vincula.
    pub fn add(&self, name: &str, data_base64: &str) -> Result<AttachmentInfo, AppError> {
        let name = clean_name(name);
        // Recusa antes de decodificar: base64 ocupa 4/3 do tamanho real.
        let estimated = (data_base64.len() as u64 / 4) * 3;
        if estimated > MAX_ATTACHMENT_BYTES + 3 {
            let limit = format_size(MAX_ATTACHMENT_BYTES);
            return Err(AppError::RuleViolated(match locale() {
                Locale::PtBr => format!("{name} passa do limite de {limit} por arquivo."),
                Locale::En => format!("{name} is over the {limit} limit per file."),
            }));
        }
        let data = STANDARD
            .decode(data_base64.trim())
            .map_err(|_| AppError::InvalidParams(format!("{name}: {}", tr("conteúdo em base64 inválido", "invalid base64 content"))))?;
        let (kind, media_type) = classify(&name, &data).map_err(AppError::RuleViolated)?;
        let info = AttachmentInfo { id: uuid::Uuid::new_v4().to_string(), name, media_type: media_type.into(), size_bytes: data.len() as u64, kind };
        self.store.add_pending(&info, &data).map_err(AppError::Internal)?;
        Ok(info)
    }

    /// Remove um anexo que o usuário tirou do compositor. Anexo já enviado não sai por aqui.
    pub fn discard(&self, id: &str) -> Result<bool, AppError> {
        self.store.discard_pending(id).map_err(AppError::Internal)
    }

    /// Conteúdo para a interface mostrar (miniatura, abrir o arquivo).
    pub fn content(&self, id: &str) -> Result<AttachmentContent, AppError> {
        let (info, data) = self.store.content(id).map_err(AppError::Internal)?.ok_or_else(|| AppError::NotFound(format!("{} '{id}'", tr("anexo", "attachment"))))?;
        Ok(AttachmentContent { info, data_base64: STANDARD.encode(&data.0) })
    }

    /// Ao abrir o app: anexos deixados no compositor e nunca enviados.
    pub fn discard_all_pending(&self) -> Result<usize, AppError> {
        self.store.discard_all_pending().map_err(AppError::Internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::storage::sqlite_conversations::SqliteConversationRepository;
    use crate::domain::attachment::AttachmentKind;

    fn service() -> AttachmentService {
        AttachmentService::new(Arc::new(SqliteConversationRepository::open_in_memory()))
    }

    #[test]
    fn adds_recognizes_returns_and_discards() {
        let service = service();
        let png = b"\x89PNG\r\n\x1a\nresto";
        let info = service.add("C:\\fotos\\tela.png", &STANDARD.encode(png)).unwrap();
        assert_eq!((info.name.as_str(), info.kind, info.size_bytes), ("tela.png", AttachmentKind::Image, png.len() as u64));
        let content = service.content(&info.id).unwrap();
        assert_eq!(STANDARD.decode(content.data_base64).unwrap(), png);
        assert!(service.discard(&info.id).unwrap());
        assert!(matches!(service.content(&info.id), Err(AppError::NotFound(_))));
    }

    #[test]
    fn refuses_invalid_and_unsupported_files() {
        let service = service();
        assert!(matches!(service.add("a.txt", "@@@"), Err(AppError::InvalidParams(_))));
        assert!(matches!(service.add("a.bin", &STANDARD.encode(b"\0\x01\x02")), Err(AppError::RuleViolated(_))));
        let huge = "A".repeat((MAX_ATTACHMENT_BYTES as usize / 3) * 4 + 8);
        assert!(matches!(service.add("enorme.pdf", &huge), Err(AppError::RuleViolated(_))));
    }
}
