//! Aba Tarefa: a tarefa do YouTrack ligada à conversa. A chave (`CLOUD-30320`) é procurada nas branches da execução, no
//! plano e no pedido. As chaves serializadas são contrato com a interface: não renomear.
use chrono::{DateTime, Utc};
use serde::Serialize;

/// Quantas chaves candidatas são consultadas no YouTrack antes de desistir (um texto pode citar outras siglas).
pub const MAX_ISSUE_LOOKUPS: usize = 3;
/// Comentário que aciona, na empresa, a revisão dos MRs da tarefa por IA.
pub const DEV_IA_REVIEW_COMMAND: &str = "/dev-ia-review";
/// Trechos de um link de merge request do GitLab (`.../-/merge_requests/203`) e de pull request do GitHub (`.../pull/12`).
const MERGE_REQUEST_LINKS: [&str; 2] = ["/merge_requests/", "/pull/"];

/// Papel do campo na ficha: os quatro principais viram destaque, o resto entra na lista de campos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IssueFieldKind {
    State,
    Priority,
    Type,
    Assignee,
    Other,
}

/// Cores do valor no YouTrack (as do próprio quadro).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldColor {
    pub background: String,
    pub foreground: String,
}

/// Campo preenchido da tarefa, com o valor já como texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueField {
    pub name: String,
    pub value: String,
    pub kind: IssueFieldKind,
    pub color: Option<FieldColor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueUser {
    pub login: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueComment {
    /// Identificador do comentário no YouTrack (para apagá-lo).
    pub id: String,
    pub author: Option<IssueUser>,
    /// Escrito pelo usuário do token: só esses a aba deixa apagar.
    pub is_mine: bool,
    /// Markdown do YouTrack.
    pub text: String,
    pub created_at: Option<DateTime<Utc>>,
    /// Comentários HTML (`<!-- marcador -->`) que o texto mostrado esconde: voltam ao fim do texto ao editar, para quem os
    /// procura (ex.: o worker que marca os próprios comentários) continuar achando.
    #[serde(skip)]
    pub hidden_markers: String,
}

/// A tarefa como a aba mostra: título, campos, descrição e comentários.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetails {
    pub key: String,
    pub summary: String,
    /// Markdown do YouTrack.
    pub description: Option<String>,
    pub url: String,
    pub reporter: Option<IssueUser>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub fields: Vec<IssueField>,
    pub tags: Vec<String>,
    pub comments: Vec<IssueComment>,
}

impl IssueDetails {
    /// Cabe pedir a revisão por IA (`/dev-ia-review`) quando algum comentário cita um MR da tarefa: um link de merge
    /// request na mesma linha da chave dela (ex.: o checklist de resolução, `[repositório | CLOUD-1234](.../merge_requests/203)`).
    pub fn can_request_review(&self) -> bool {
        self.comments.iter().flat_map(|comment| comment.text.lines()).any(|line| cites_merge_request_of(line, &self.key))
    }
}

/// A linha tem um link de MR (`merge_requests/<número>` ou `pull/<número>`) e a chave da tarefa.
fn cites_merge_request_of(line: &str, key: &str) -> bool {
    let has_merge_request = MERGE_REQUEST_LINKS.iter().any(|link| {
        line.match_indices(link).any(|(start, found)| line[start + found.len()..].starts_with(|c: char| c.is_ascii_digit()))
    });
    has_merge_request && find_issue_keys([line]).iter().any(|found| found == key)
}

/// Papel de um campo pelo nome (inglês ou português) e pelo tipo do YouTrack: o Estado é o único com tipo próprio.
pub fn issue_field_kind(name: &str, youtrack_type: &str) -> IssueFieldKind {
    if youtrack_type == "StateIssueCustomField" {
        return IssueFieldKind::State;
    }
    match name.to_lowercase().as_str() {
        "state" | "estado" => IssueFieldKind::State,
        "priority" | "prioridade" => IssueFieldKind::Priority,
        "type" | "tipo" => IssueFieldKind::Type,
        "assignee" | "responsável" | "responsavel" => IssueFieldKind::Assignee,
        _ => IssueFieldKind::Other,
    }
}

/// Chaves de tarefa (`PROJETO-123`) nos textos, na ordem em que aparecem e sem repetir. O projeto começa com letra
/// maiúscula e tem ao menos duas letras ou dígitos; a chave não pode estar colada a outra letra ou dígito.
pub fn find_issue_keys<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for text in texts {
        let chars: Vec<char> = text.chars().collect();
        let mut index = 0;
        while index < chars.len() {
            let glued = index > 0 && chars[index - 1].is_alphanumeric();
            if glued || !chars[index].is_ascii_uppercase() {
                index += 1;
                continue;
            }
            let mut end = index;
            while end < chars.len() && (chars[end].is_ascii_uppercase() || chars[end].is_ascii_digit() || chars[end] == '_') {
                end += 1;
            }
            let digits_start = end + 1;
            let mut digits_end = digits_start;
            while digits_end < chars.len() && chars[digits_end].is_ascii_digit() {
                digits_end += 1;
            }
            let is_key = end - index >= 2
                && chars.get(end) == Some(&'-')
                && digits_end > digits_start
                && !chars.get(digits_end).is_some_and(|c| c.is_alphanumeric());
            if is_key {
                let key: String = chars[index..digits_end].iter().collect();
                if !keys.contains(&key) {
                    keys.push(key);
                }
                index = digits_end;
            } else {
                index = end.max(index + 1);
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_is_requested_only_when_a_comment_cites_a_merge_request_of_the_issue() {
        let issue = |comments: &[&str]| IssueDetails {
            key: "CLOUD-1234".into(),
            summary: String::new(),
            description: None,
            url: String::new(),
            reporter: None,
            created_at: None,
            updated_at: None,
            fields: Vec::new(),
            tags: Vec::new(),
            comments: comments
                .iter()
                .map(|text| IssueComment {
                    id: String::new(),
                    author: None,
                    is_mine: false,
                    text: (*text).into(),
                    created_at: None,
                    hidden_markers: String::new(),
                })
                .collect(),
        };
        let resolution = "## MRs\n* [pedidos-backend | CLOUD-1234](https://gitlab/grupo/x/-/merge_requests/1105)";
        assert!(issue(&["Sem MR ainda", resolution]).can_request_review());
        assert!(!issue(&["* [x | CLOUD-99](https://gitlab/x/-/merge_requests/1)"]).can_request_review(), "MR de outra tarefa");
        assert!(!issue(&["| CLOUD-1234 | [commit](https://gitlab/x/-/commit/7b59) |"]).can_request_review(), "commit não é MR");
        assert!(!issue(&["CLOUD-1234 em https://gitlab/x/-/merge_requests/"]).can_request_review(), "link sem o número");
        assert!(issue(&["* [site | CLOUD-1234](https://github.com/ana/site/pull/12)"]).can_request_review(), "pull request do GitHub");
        assert!(!issue(&[]).can_request_review());
    }

    #[test]
    fn finds_keys_in_order_without_glued_or_lowercase_matches() {
        let keys = find_issue_keys([
            "feature/CLOUD-30320",
            "Corrigir CLOUD-30320 e ver também PORTAL-7; ignore x-1, ABC-12x, aCLOUD-9 e A-1.",
            "Relacionada: (CLOUD_FIN-42)",
        ]);
        assert_eq!(keys, vec!["CLOUD-30320", "PORTAL-7", "CLOUD_FIN-42"]);
    }

    #[test]
    fn field_kinds_come_from_the_name_or_the_state_type() {
        assert_eq!(issue_field_kind("Situação", "StateIssueCustomField"), IssueFieldKind::State);
        assert_eq!(issue_field_kind("Priority", "SingleEnumIssueCustomField"), IssueFieldKind::Priority);
        assert_eq!(issue_field_kind("Responsável", "SingleUserIssueCustomField"), IssueFieldKind::Assignee);
        assert_eq!(issue_field_kind("Squad", "SingleEnumIssueCustomField"), IssueFieldKind::Other);
    }
}
