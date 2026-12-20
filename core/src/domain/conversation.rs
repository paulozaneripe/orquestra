use chrono::{DateTime, Utc};
use crate::domain::effort::{Effort, PermissionMode};
use serde::{Deserialize, Serialize};

use crate::domain::agent::ModelRef;
use crate::domain::attachment::AttachmentInfo;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::{Run, StepKind, Verdict};
use crate::domain::routing::RouteNote;
use crate::domain::tools::ToolActivity;

const TITLE_MAX_CHARS: usize = 48;
/// Título de uma conversa sem texto na primeira mensagem (gravado no idioma em uso quando ela nasce).
fn default_title() -> &'static str {
    tr("Nova conversa", "New conversation")
}
/// Respostas completas em que se tenta gerar o título; depois disso fica o da primeira mensagem.
pub const MAX_TITLE_ATTEMPTS: u8 = 3;
/// Limite do título dado pelo usuário: o painel corta na largura, mas o texto inteiro fica salvo.
pub const MAX_MANUAL_TITLE_CHARS: usize = 80;

/// De onde veio o título. Os valores serializados são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TitleSource {
    /// Primeira linha da primeira mensagem do usuário (provisório).
    Derived,
    /// Resumo gerado por um LLM quando a conversa já tinha assunto.
    Generated,
    /// Escolhido pelo usuário: nunca é trocado automaticamente.
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

/// Estado de uma mensagem. Os valores serializados são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageStatus {
    Streaming,
    Complete,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub content: String,
    pub status: MessageStatus,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Arquivos enviados com a mensagem (só os dados; o conteúdo fica no banco).
    pub attachments: Vec<AttachmentInfo>,
    /// Agente da fila que escreveu a resposta; `None` no chat livre e nas mensagens do usuário.
    pub agent_id: Option<String>,
    /// Execução da fila a que a resposta pertence.
    pub run_id: Option<String>,
    /// O que a resposta representa na execução (plano, implementação, voto de juiz...).
    pub step: Option<StepKind>,
    /// Veredito lido da resposta (Testador, juízes) ou calculado (painel).
    pub verdict: Option<Verdict>,
    /// Contexto ocupado nesta resposta (entrada + saída, em tokens): o anel de cada agente na fila.
    pub context_tokens: Option<u64>,
    /// Mensagem do usuário levada pela escolha automática: quem a atendeu e por quê (a linha abaixo dela na conversa).
    pub routing: Option<RouteNote>,
}

impl Message {
    pub fn user(content: String) -> Self {
        Self {
            id: new_id(),
            role: Role::User,
            content,
            status: MessageStatus::Complete,
            provider_id: None,
            model: None,
            created_at: Utc::now(),
            attachments: Vec::new(),
            agent_id: None,
            run_id: None,
            step: None,
            verdict: None,
            context_tokens: None,
            routing: None,
        }
    }

    /// Título provisório que a mensagem sugere: a primeira linha do texto ou, só com anexos, o nome do primeiro.
    pub fn title_hint(&self) -> String {
        match self.attachments.first() {
            Some(attachment) if self.content.trim().is_empty() => clip_title(&attachment.name),
            _ => derive_title(&self.content),
        }
    }

    pub fn with_attachments(mut self, attachments: Vec<AttachmentInfo>) -> Self {
        self.attachments = attachments;
        self
    }

    pub fn assistant_placeholder(provider_id: &str, model: &str) -> Self {
        Self {
            id: new_id(),
            role: Role::Assistant,
            content: String::new(),
            status: MessageStatus::Streaming,
            provider_id: Some(provider_id.into()),
            model: Some(model.into()),
            created_at: Utc::now(),
            attachments: Vec::new(),
            agent_id: None,
            run_id: None,
            step: None,
            verdict: None,
            context_tokens: None,
            routing: None,
        }
    }

    /// Resposta de um agente da fila que começa agora (em streaming).
    pub fn agent_placeholder(agent_id: &str, run_id: &str, step: StepKind, model: &ModelRef) -> Self {
        Self {
            agent_id: Some(agent_id.into()),
            run_id: Some(run_id.into()),
            step: Some(step),
            ..Self::assistant_placeholder(&model.provider_id, &model.model)
        }
    }

    /// Mensagem escrita pelo próprio núcleo em nome de um agente (ex.: o veredito do painel), já completa.
    pub fn agent_note(agent_id: &str, run_id: &str, step: StepKind, content: String, verdict: Option<Verdict>) -> Self {
        Self {
            content,
            status: MessageStatus::Complete,
            provider_id: None,
            model: None,
            verdict,
            ..Self::agent_placeholder(agent_id, run_id, step, &ModelRef { provider_id: String::new(), model: String::new(), effort: Effort::default() })
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub title_source: TitleSource,
    /// Tentativas de gerar o título já feitas (interno).
    #[serde(skip)]
    pub title_attempts: u8,
    pub agent_id: String,
    /// Fila de orquestração do chat; `None` = chat livre.
    pub queue_id: Option<String>,
    pub provider_id: String,
    pub model: String,
    /// Esforço pedido ao modelo na última mensagem enviada.
    pub effort: Effort,
    /// Até onde os agentes da conversa agem sem perguntar (vale para todos os agentes dela).
    pub permission_mode: PermissionMode,
    /// Contexto ocupado depois da última resposta (entrada + saída, em tokens); `None` antes da primeira.
    pub context_tokens: Option<u64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Execução mais recente da fila (chat de fila); `None` no chat livre ou antes do primeiro pedido.
    pub run: Option<Run>,
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub agent_id: String,
    pub queue_id: Option<String>,
    pub provider_id: String,
    pub model: String,
    pub effort: Effort,
    pub permission_mode: PermissionMode,
    pub context_tokens: Option<u64>,
    pub updated_at: DateTime<Utc>,
}

impl Conversation {
    pub fn new(agent_id: &str, queue_id: Option<&str>, provider_id: &str, model: &str) -> Self {
        let now = Utc::now();
        Self {
            id: new_id(),
            title: default_title().into(),
            title_source: TitleSource::Derived,
            title_attempts: 0,
            agent_id: agent_id.into(),
            queue_id: queue_id.map(Into::into),
            provider_id: provider_id.into(),
            model: model.into(),
            effort: Effort::default(),
            permission_mode: PermissionMode::default(),
            context_tokens: None,
            created_at: now,
            updated_at: now,
            run: None,
            messages: Vec::new(),
        }
    }

    /// Adiciona a mensagem e, se for a primeira do usuário, deriva o título dela.
    pub fn push_message(&mut self, message: Message) {
        let is_first_user_message = message.role == Role::User && !self.has_user_messages();
        if is_first_user_message {
            self.title = message.title_hint();
        }
        self.messages.push(message);
        self.touch();
    }

    /// Reserva uma tentativa de gerar o título: só enquanto ele ainda é o provisório e restam tentativas.
    pub fn claim_title_attempt(&mut self) -> bool {
        if self.title_source != TitleSource::Derived || self.title_attempts >= MAX_TITLE_ATTEMPTS {
            return false;
        }
        self.title_attempts += 1;
        true
    }

    /// Troca o título provisório pelo gerado. Retorna false se o título já não é o provisório.
    pub fn apply_generated_title(&mut self, title: &str) -> bool {
        if self.title_source != TitleSource::Derived {
            return false;
        }
        self.title = clip_title(title);
        self.title_source = TitleSource::Generated;
        true
    }

    /// Título escolhido pelo usuário; a partir daí o automático não o troca mais.
    pub fn rename(&mut self, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err(tr("O título não pode ficar vazio.", "The title can't be empty.").into());
        }
        let length = title.chars().count();
        if length > MAX_MANUAL_TITLE_CHARS {
            return Err(match locale() {
                Locale::PtBr => format!("O título tem {length} caracteres; o limite é {MAX_MANUAL_TITLE_CHARS}."),
                Locale::En => format!("The title has {length} characters; the limit is {MAX_MANUAL_TITLE_CHARS}."),
            });
        }
        self.title = title.to_string();
        self.title_source = TitleSource::Manual;
        Ok(())
    }

    pub fn find_message_mut(&mut self, message_id: &str) -> Option<&mut Message> {
        self.messages.iter_mut().find(|m| m.id == message_id)
    }

    pub fn summary(&self) -> ConversationSummary {
        ConversationSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            agent_id: self.agent_id.clone(),
            queue_id: self.queue_id.clone(),
            provider_id: self.provider_id.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            permission_mode: self.permission_mode,
            context_tokens: self.context_tokens,
            updated_at: self.updated_at,
        }
    }

    pub fn touch(&mut self) {
        self.updated_at = Utc::now();
    }

    fn has_user_messages(&self) -> bool {
        self.messages.iter().any(|m| m.role == Role::User)
    }
}

/// Título = primeira linha do conteúdo, limitada a TITLE_MAX_CHARS caracteres.
pub fn derive_title(content: &str) -> String {
    let first_line = content.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if first_line.is_empty() {
        return default_title().into();
    }
    clip_title(first_line)
}

/// Limita o título a TITLE_MAX_CHARS caracteres, com reticências quando corta.
pub fn clip_title(title: &str) -> String {
    let title = title.trim();
    if title.chars().count() <= TITLE_MAX_CHARS {
        return title.into();
    }
    let truncated: String = title.chars().take(TITLE_MAX_CHARS - 1).collect();
    format!("{}…", truncated.trim_end())
}

/// Conversa aberta na interface: só as mensagens mais recentes; as anteriores vêm por página.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationView {
    #[serde(flatten)]
    pub conversation: Conversation,
    pub has_older_messages: bool,
    /// Chamadas de ferramenta das mensagens carregadas, na ordem em que começaram.
    pub tool_calls: Vec<ToolActivity>,
}

/// Bloco de mensagens anteriores, em ordem cronológica.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagePage {
    pub messages: Vec<Message>,
    pub has_older_messages: bool,
    /// Chamadas de ferramenta dessas mensagens, na ordem em que começaram.
    pub tool_calls: Vec<ToolActivity>,
}

/// Posição na lista de conversas (mais recentes primeiro): a próxima página começa depois dela.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationCursor {
    pub updated_at: DateTime<Utc>,
    pub id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPage {
    pub items: Vec<ConversationSummary>,
    /// `None` = não há mais conversas.
    pub next_cursor: Option<ConversationCursor>,
}

/// Trecho de uma mensagem encontrada na busca; `matched` marca os termos pesquisados.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetPart {
    pub text: String,
    pub matched: bool,
}

/// Conversa encontrada na busca, com o trecho da mensagem que mais combina (se o acerto não foi só no título).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSearchHit {
    pub conversation_id: String,
    pub title: String,
    pub updated_at: DateTime<Utc>,
    pub snippet: Option<Vec<SnippetPart>>,
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_uses_first_non_empty_line() {
        assert_eq!(derive_title("\n  Olá mundo \nsegunda"), "Olá mundo");
    }

    #[test]
    fn title_is_truncated_on_char_boundary() {
        let long = "ç".repeat(100);
        let title = derive_title(&long);
        assert_eq!(title.chars().count(), TITLE_MAX_CHARS);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn title_defaults_when_blank() {
        assert_eq!(derive_title("   "), "Nova conversa");
        assert_eq!(crate::domain::locale::with_locale(Locale::En, || derive_title("   ")), "New conversation");
    }

    #[test]
    fn generated_title_replaces_only_the_provisional_one_and_attempts_are_limited() {
        let mut c = Conversation::new("a", None, "p", "m");
        for _ in 0..MAX_TITLE_ATTEMPTS {
            assert!(c.claim_title_attempt());
        }
        assert!(!c.claim_title_attempt(), "tentativas esgotadas");

        let mut c = Conversation::new("a", None, "p", "m");
        assert!(c.apply_generated_title("Integração do MCP"));
        assert_eq!((c.title.as_str(), c.title_source), ("Integração do MCP", TitleSource::Generated));
        assert!(!c.apply_generated_title("Outro"), "o gerado não é trocado de novo");
        assert!(!c.claim_title_attempt());
    }

    #[test]
    fn manual_title_is_validated_and_never_replaced() {
        let mut c = Conversation::new("a", None, "p", "m");
        assert!(c.rename("   ").is_err());
        assert!(c.rename(&"x".repeat(MAX_MANUAL_TITLE_CHARS + 1)).is_err());
        c.rename("  Meu título  ").unwrap();
        assert_eq!((c.title.as_str(), c.title_source), ("Meu título", TitleSource::Manual));
        assert!(!c.claim_title_attempt());
        assert!(!c.apply_generated_title("Automático"));
    }

    #[test]
    fn only_first_user_message_sets_title() {
        let mut c = Conversation::new("a", None, "p", "m");
        c.push_message(Message::user("primeira".into()));
        c.push_message(Message::user("segunda".into()));
        assert_eq!(c.title, "primeira");
    }
}
