//! Arquivos anexados a uma mensagem: o que é aceito, como é reconhecido e os limites de tamanho.
//! O tipo vem do conteúdo (assinatura do arquivo), não só da extensão: um .png que não é PNG é recusado.
use serde::{Deserialize, Serialize};

use crate::domain::locale::{locale, tr, Locale};

/// Tipo do anexo. Os valores serializados são contrato (banco e interface): não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    /// PNG, JPEG, GIF ou WebP: vai ao modelo como imagem.
    Image,
    /// PDF: vai ao modelo como documento (texto e páginas).
    Pdf,
    /// Texto UTF-8 (código, Markdown, JSON, CSV…): vai ao modelo como texto, com o nome do arquivo.
    Text,
}

/// Dados de um anexo, sem o conteúdo (que fica no banco e só é lido para montar o pedido ao modelo).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size_bytes: u64,
    pub kind: AttachmentKind,
}

/// Limites alinhados ao que as APIs aceitam (a Anthropic recusa imagens acima de 5 MB).
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_PDF_BYTES: u64 = 20 * 1024 * 1024;
/// Texto grande pesa em toda chamada da conversa (o histórico vai inteiro): 512 KB é ~130 mil tokens.
pub const MAX_TEXT_BYTES: u64 = 512 * 1024;
/// Maior arquivo aceito de qualquer tipo: acima disso nem é lido do disco.
pub const MAX_ATTACHMENT_BYTES: u64 = MAX_PDF_BYTES;
pub const MAX_ATTACHMENTS_PER_MESSAGE: usize = 10;
pub const MAX_ATTACHMENT_BYTES_PER_MESSAGE: u64 = 30 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 200;

fn unsupported() -> &'static str {
    tr(
        "Formato não suportado: anexe imagens (PNG, JPEG, GIF, WebP), PDF ou arquivos de texto.",
        "Unsupported format: attach images (PNG, JPEG, GIF, WebP), PDF or text files.",
    )
}

impl AttachmentKind {
    pub fn max_bytes(self) -> u64 {
        match self {
            Self::Image => MAX_IMAGE_BYTES,
            Self::Pdf => MAX_PDF_BYTES,
            Self::Text => MAX_TEXT_BYTES,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => tr("imagem", "image"),
            Self::Pdf => "PDF",
            Self::Text => tr("arquivo de texto", "text file"),
        }
    }
}

/// Reconhece e valida o arquivo. Devolve o tipo e o media type que vai ao modelo.
pub fn classify(name: &str, bytes: &[u8]) -> Result<(AttachmentKind, &'static str), String> {
    if bytes.is_empty() {
        return Err(format!("{name} {}", tr("está vazio.", "is empty.")));
    }
    let (kind, media_type) = match signature(bytes) {
        Some(found) => found,
        None if is_text(bytes) => (AttachmentKind::Text, "text/plain"),
        None => return Err(format!("{name}: {}", unsupported())),
    };
    let size = bytes.len() as u64;
    if size > kind.max_bytes() {
        let (size, limit) = (format_size(size), format_size(kind.max_bytes()));
        return Err(match locale() {
            Locale::PtBr => format!("{name} tem {size}; o limite para {} é {limit}.", kind.label()),
            Locale::En => format!("{name} is {size}; the {} limit is {limit}.", kind.label()),
        });
    }
    Ok((kind, media_type))
}

/// Nome exibido e enviado ao modelo: sem pastas, sem caracteres de controle e com tamanho limitado.
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() { tr("arquivo", "file").into() } else { cleaned.into() }
}

/// Regras de uma mensagem: quantidade e soma dos tamanhos.
pub fn check_message_attachments(attachments: &[AttachmentInfo]) -> Result<(), String> {
    if attachments.len() > MAX_ATTACHMENTS_PER_MESSAGE {
        return Err(match locale() {
            Locale::PtBr => format!("Uma mensagem aceita até {MAX_ATTACHMENTS_PER_MESSAGE} anexos."),
            Locale::En => format!("A message accepts up to {MAX_ATTACHMENTS_PER_MESSAGE} attachments."),
        });
    }
    let total: u64 = attachments.iter().map(|a| a.size_bytes).sum();
    if total > MAX_ATTACHMENT_BYTES_PER_MESSAGE {
        let (total, limit) = (format_size(total), format_size(MAX_ATTACHMENT_BYTES_PER_MESSAGE));
        return Err(match locale() {
            Locale::PtBr => format!("Os anexos somam {total}; o limite por mensagem é {limit}."),
            Locale::En => format!("The attachments add up to {total}; the limit per message is {limit}."),
        });
    }
    Ok(())
}

/// Tamanho para mensagens, com a vírgula ou o ponto decimal do idioma em uso.
pub fn format_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MB {
        let size = format!("{:.1} MB", bytes as f64 / MB);
        match locale() {
            Locale::PtBr => size.replace('.', ","),
            Locale::En => size,
        }
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

fn signature(bytes: &[u8]) -> Option<(AttachmentKind, &'static str)> {
    let image = |media_type| Some((AttachmentKind::Image, media_type));
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => image("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => image("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => image("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => image("image/webp"),
        [b'%', b'P', b'D', b'F', b'-', ..] => Some((AttachmentKind::Pdf, "application/pdf")),
        _ => None,
    }
}

/// UTF-8 válido e sem bytes nulos (arquivos binários quase sempre têm).
fn is_text(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::locale::with_locale;

    #[test]
    fn recognizes_files_by_content() {
        assert_eq!(classify("a.png", b"\x89PNG\r\n\x1a\n...").unwrap(), (AttachmentKind::Image, "image/png"));
        assert_eq!(classify("foto.jpeg", b"\xFF\xD8\xFF\xE0...").unwrap().1, "image/jpeg");
        assert_eq!(classify("x.webp", b"RIFF\0\0\0\0WEBPVP8 ").unwrap().1, "image/webp");
        assert_eq!(classify("doc.pdf", b"%PDF-1.7\n...").unwrap(), (AttachmentKind::Pdf, "application/pdf"));
        assert_eq!(classify("main.rs", "fn main() { println!(\"olá\"); }".as_bytes()).unwrap().0, AttachmentKind::Text);
        assert!(classify("falso.png", b"\0\x01binario").is_err(), "extensão não engana");
        assert!(classify("vazio.txt", b"").is_err());
    }

    #[test]
    fn enforces_size_limits_per_kind_and_per_message() {
        let big_text = vec![b'a'; MAX_TEXT_BYTES as usize + 1];
        let error = classify("grande.txt", &big_text).unwrap_err();
        assert!(error.contains("512 KB"), "{error}");

        let info = |size| AttachmentInfo { id: "a".into(), name: "a".into(), media_type: "x".into(), size_bytes: size, kind: AttachmentKind::Pdf };
        assert!(check_message_attachments(&vec![info(1); MAX_ATTACHMENTS_PER_MESSAGE]).is_ok());
        assert!(check_message_attachments(&vec![info(1); MAX_ATTACHMENTS_PER_MESSAGE + 1]).is_err());
        assert!(check_message_attachments(&[info(MAX_PDF_BYTES), info(MAX_PDF_BYTES)]).is_err());
    }

    #[test]
    fn names_lose_folders_and_control_characters() {
        assert_eq!(clean_name("C:\\Users\\eu\\relatório.pdf"), "relatório.pdf");
        assert_eq!(clean_name("pasta/sub/a\u{0007}.txt"), "a.txt");
        assert_eq!(clean_name("   "), "arquivo");
        assert_eq!(format_size(1536), "2 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5,0 MB");
    }

    #[test]
    fn limits_and_sizes_follow_the_english_language() {
        with_locale(Locale::En, || {
            assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
            let error = classify("big.txt", &vec![b'a'; MAX_TEXT_BYTES as usize + 1]).unwrap_err();
            assert_eq!(error, "big.txt is 513 KB; the text file limit is 512 KB.");
            assert!(classify("x.bin", b"\0\x01").unwrap_err().contains("Unsupported format"));
            assert_eq!(clean_name("   "), "file");
        });
    }
}
