//! Aba Tarefa pela API REST do YouTrack: a tarefa com os campos preenchidos, a descrição e os comentários, e o comentário
//! que o usuário pede pelo botão da aba (`/dev-ia-review`).
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Local, TimeZone, Utc};
use reqwest::{Client, StatusCode};
use serde_json::Value;

use super::http_client;
use crate::application::ports::{IntegrationAccess, IssueTracker};
use crate::domain::issue::{issue_field_kind, FieldColor, IssueComment, IssueDetails, IssueField, IssueUser};
use crate::domain::locale::{locale, tr, Locale};

const TIMEOUT: Duration = Duration::from_secs(20);
/// Só o que a aba mostra.
const ISSUE_FIELDS: &str = "idReadable,summary,description,created,updated,reporter(login,fullName),tags(name),\
customFields(name,$type,value(name,login,fullName,presentation,text,color(background,foreground)),projectCustomField(field(fieldType(id)))),\
comments(id,text,created,deleted,author(login,fullName))";

pub struct YoutrackIssueTracker {
    client: Client,
}

impl YoutrackIssueTracker {
    pub fn new() -> Self {
        Self { client: http_client(TIMEOUT) }
    }
}

#[async_trait]
impl IssueTracker for YoutrackIssueTracker {
    async fn issue(&self, access: &IntegrationAccess, key: &str) -> Result<Option<IssueDetails>, String> {
        let base_url = access.base_url.trim_end_matches('/');
        let request = self
            .client
            .get(format!("{base_url}/api/issues/{key}"))
            .query(&[("fields", ISSUE_FIELDS)])
            .bearer_auth(&access.token)
            .header("Accept", "application/json")
            .send();
        // Quem é o usuário do token, junto com a tarefa: marca os comentários dele.
        let (response, me) = tokio::join!(request, self.token_login(access));
        let response = response.map_err(unreachable_youtrack)?;
        match response.status() {
            StatusCode::NOT_FOUND => return Ok(None),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(tr(
                    "O YouTrack recusou o token: reconecte-o em Configurações > Integrações.",
                    "YouTrack rejected the token: reconnect it in Settings > Integrations.",
                )
                .into());
            }
            status if !status.is_success() => {
                return Err(match locale() {
                    Locale::PtBr => format!("O YouTrack respondeu {status} ao buscar a tarefa {key}."),
                    Locale::En => format!("YouTrack responded {status} when fetching the task {key}."),
                });
            }
            _ => {}
        }
        let body: Value = response
            .json()
            .await
            .map_err(|_| {
                tr("O YouTrack respondeu algo que não é uma tarefa.", "YouTrack responded with something that is not a task.").to_string()
            })?;
        Ok(parse_issue(&body, base_url, me.as_deref()))
    }

    async fn add_comment(&self, access: &IntegrationAccess, key: &str, text: &str) -> Result<(), String> {
        let base_url = access.base_url.trim_end_matches('/');
        let response = self
            .client
            .post(format!("{base_url}/api/issues/{key}/comments"))
            .query(&[("fields", "id")])
            .bearer_auth(&access.token)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "text": text }))
            .send()
            .await
            .map_err(unreachable_youtrack)?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(tr(
                "O YouTrack recusou o comentário: o token não pode comentar nesta tarefa.",
                "YouTrack rejected the comment: the token cannot comment on this task.",
            )
            .into()),
            status if !status.is_success() => Err(match locale() {
                Locale::PtBr => format!("O YouTrack respondeu {status} ao comentar na tarefa {key}."),
                Locale::En => format!("YouTrack responded {status} when commenting on the task {key}."),
            }),
            _ => Ok(()),
        }
    }

    async fn update_comment(&self, access: &IntegrationAccess, key: &str, comment_id: &str, text: &str) -> Result<(), String> {
        let base_url = access.base_url.trim_end_matches('/');
        let response = self
            .client
            .post(format!("{base_url}/api/issues/{key}/comments/{comment_id}"))
            .query(&[("fields", "id")])
            .bearer_auth(&access.token)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "text": text }))
            .send()
            .await
            .map_err(unreachable_youtrack)?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(tr(
                "O YouTrack recusou a edição: o token não pode editar este comentário.",
                "YouTrack refused the edit: the token cannot edit this comment.",
            )
            .into()),
            status if !status.is_success() => Err(match locale() {
                Locale::PtBr => format!("O YouTrack respondeu {status} ao editar o comentário da tarefa {key}."),
                Locale::En => format!("YouTrack responded {status} when editing the comment on the task {key}."),
            }),
            _ => Ok(()),
        }
    }

    async fn search_users(&self, access: &IntegrationAccess, query: &str) -> Result<Vec<IssueUser>, String> {
        let base_url = access.base_url.trim_end_matches('/');
        let response = self
            .client
            .get(format!("{base_url}/api/users"))
            .query(&[("fields", "login,fullName,banned"), ("query", query), ("$top", USER_SUGGESTIONS)])
            .bearer_auth(&access.token)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(unreachable_youtrack)?;
        if !response.status().is_success() {
            return Err(match locale() {
                Locale::PtBr => format!("O YouTrack respondeu {} ao buscar usuários.", response.status()),
                Locale::En => format!("YouTrack responded {} when searching users.", response.status()),
            });
        }
        let body: Value = response.json().await.map_err(|error| error.to_string())?;
        Ok(parse_users(&body))
    }

    async fn delete_comment(&self, access: &IntegrationAccess, key: &str, comment_id: &str) -> Result<(), String> {
        let base_url = access.base_url.trim_end_matches('/');
        // Marca como apagado em vez de apagar de vez: o comentário fica na lixeira do YouTrack e pode ser restaurado lá.
        let response = self
            .client
            .post(format!("{base_url}/api/issues/{key}/comments/{comment_id}"))
            .query(&[("fields", "id,deleted")])
            .bearer_auth(&access.token)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "deleted": true }))
            .send()
            .await
            .map_err(unreachable_youtrack)?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(tr(
                    "O YouTrack recusou apagar o comentário: o token não tem permissão para isso nesta tarefa.",
                    "YouTrack refused to delete the comment: the token is not allowed to on this task.",
                )
                .into());
            }
            status if !status.is_success() => {
                return Err(match locale() {
                    Locale::PtBr => format!("O YouTrack respondeu {status} ao apagar o comentário da tarefa {key}."),
                    Locale::En => format!("YouTrack responded {status} when deleting the comment on the task {key}."),
                });
            }
            _ => {}
        }
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if body.get("deleted").and_then(Value::as_bool) == Some(true) {
            Ok(())
        } else {
            Err(tr("O YouTrack não marcou o comentário como apagado.", "YouTrack did not mark the comment as deleted.").into())
        }
    }
}

impl YoutrackIssueTracker {
    /// Login do usuário do token, ou `None` se o YouTrack não responder: sem ele, nenhum comentário é dado como seu.
    async fn token_login(&self, access: &IntegrationAccess) -> Option<String> {
        let base_url = access.base_url.trim_end_matches('/');
        let response = self
            .client
            .get(format!("{base_url}/api/users/me"))
            .query(&[("fields", "login")])
            .bearer_auth(&access.token)
            .header("Accept", "application/json")
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let body: Value = response.json().await.ok()?;
        text_of(&body, "login")
    }
}

fn unreachable_youtrack(error: reqwest::Error) -> String {
    match locale() {
        Locale::PtBr => format!("Não foi possível falar com o YouTrack ({error})"),
        Locale::En => format!("Could not reach YouTrack ({error})"),
    }
}

/// Monta a tarefa a partir da resposta da API. Campos vazios ficam de fora. `me`: o login do usuário do token.
fn parse_issue(issue: &Value, base_url: &str, me: Option<&str>) -> Option<IssueDetails> {
    let key = issue.get("idReadable")?.as_str()?.to_string();
    let fields = issue.get("customFields").and_then(Value::as_array).into_iter().flatten().filter_map(parse_field).collect();
    let comments = issue
        .get("comments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|comment| !comment.get("deleted").and_then(Value::as_bool).unwrap_or(false))
        .map(|comment| {
            let author = comment.get("author").and_then(parse_user);
            let is_mine = matches!((&author, me), (Some(author), Some(me)) if author.login == me);
            let raw_text = text_of(comment, "text").unwrap_or_default();
            IssueComment {
                id: text_of(comment, "id").unwrap_or_default(),
                author,
                is_mine,
                text: without_html_comments(&raw_text),
                hidden_markers: html_comments(&raw_text),
                created_at: timestamp(comment.get("created")),
            }
        })
        .collect();
    let tags = issue.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(|tag| text_of(tag, "name")).collect();
    Some(IssueDetails {
        url: format!("{base_url}/issue/{key}"),
        key,
        summary: text_of(issue, "summary").unwrap_or_default(),
        description: text_of(issue, "description").map(|description| without_html_comments(&description)).filter(|description| !description.is_empty()),
        reporter: issue.get("reporter").and_then(parse_user),
        created_at: timestamp(issue.get("created")),
        updated_at: timestamp(issue.get("updated")),
        fields,
        tags,
        comments,
    })
}

fn parse_field(field: &Value) -> Option<IssueField> {
    let name = text_of(field, "name")?;
    let youtrack_type = field.get("$type").and_then(Value::as_str).unwrap_or_default();
    // Data e data com hora chegam como número: só o tipo do campo no projeto diz qual é qual.
    let field_type = field.pointer("/projectCustomField/field/fieldType/id").and_then(Value::as_str).unwrap_or_default();
    let value = field.get("value")?;
    let (text, color) = match value {
        Value::Array(values) => {
            let names: Vec<String> = values.iter().filter_map(value_text).collect();
            (names.join(", "), None)
        }
        Value::Number(number) if field_type == "date and time" => (date_time_text(number.as_i64()?)?, None),
        Value::Number(number) if field_type == "date" || youtrack_type == "DateIssueCustomField" => (date_text(number.as_i64()?)?, None),
        Value::Number(number) => (number.to_string(), None),
        Value::String(text) => (text.clone(), None),
        Value::Object(_) => (value_text(value)?, value.get("color").and_then(parse_color)),
        _ => return None,
    };
    if text.trim().is_empty() {
        return None;
    }
    Some(IssueField { kind: issue_field_kind(&name, youtrack_type), name, value: text, color })
}

/// Texto de um valor de campo: nome do item, nome da pessoa, período ou texto.
fn value_text(value: &Value) -> Option<String> {
    ["name", "fullName", "presentation", "text", "login"].iter().find_map(|key| text_of(value, key))
}

fn parse_color(color: &Value) -> Option<FieldColor> {
    Some(FieldColor { background: text_of(color, "background")?, foreground: text_of(color, "foreground")? })
}

/// Quantos usuários a menção sugere por busca.
const USER_SUGGESTIONS: &str = "8";

/// Usuários de uma busca, sem os banidos (não podem ser mencionados).
fn parse_users(body: &Value) -> Vec<IssueUser> {
    let users = body.as_array().map(Vec::as_slice).unwrap_or_default();
    users.iter().filter(|user| user.get("banned").and_then(Value::as_bool) != Some(true)).filter_map(parse_user).collect()
}

fn parse_user(user: &Value) -> Option<IssueUser> {
    let login = text_of(user, "login")?;
    let name = text_of(user, "fullName").unwrap_or_else(|| login.clone());
    Some(IssueUser { login, name })
}

/// Os comentários HTML (`<!-- marcador -->`) do texto, um por linha, na ordem em que aparecem.
fn html_comments(markdown: &str) -> String {
    let mut comments = Vec::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("<!--") {
        let Some(end) = rest[start..].find("-->") else { break };
        comments.push(&rest[start..start + end + 3]);
        rest = &rest[start + end + 3..];
    }
    comments.join("\n")
}

/// O YouTrack esconde os comentários HTML (`<!-- marcador -->`) do Markdown; a aba, que não interpreta HTML, também.
fn without_html_comments(markdown: &str) -> String {
    let mut text = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(start) = rest.find("<!--") {
        text.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    text.push_str(rest);
    text.trim().to_string()
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_string).filter(|text| !text.is_empty())
}

/// O YouTrack manda datas em milissegundos desde 1970.
fn timestamp(value: Option<&Value>) -> Option<DateTime<Utc>> {
    Utc.timestamp_millis_opt(value?.as_i64()?).single()
}

/// Campo de data como dia/mês/ano (o YouTrack guarda o meio-dia UTC do dia escolhido); em inglês, mês/dia/ano.
fn date_text(millis: i64) -> Option<String> {
    Some(Utc.timestamp_millis_opt(millis).single()?.format(tr("%d/%m/%Y", "%m/%d/%Y")).to_string())
}

/// Campo de data com hora, no fuso da máquina (o núcleo roda no computador de quem usa).
fn date_time_text(millis: i64) -> Option<String> {
    Some(Local.timestamp_millis_opt(millis).single()?.format(tr("%d/%m/%Y %H:%M", "%m/%d/%Y %I:%M %p")).to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::issue::IssueFieldKind;

    #[test]
    fn reads_the_filled_fields_comments_and_link() {
        let body = json!({
            "idReadable": "CLOUD-1",
            "summary": "Validar CPF",
            "description": "Ver **regras**",
            "created": 1_762_776_000_000_i64,
            "reporter": { "login": "ana", "fullName": "Ana Lima" },
            "tags": [{ "name": "frontend" }],
            "customFields": [
                { "name": "State", "$type": "StateIssueCustomField",
                  "value": { "name": "Em andamento", "color": { "background": "#C0E3C8", "foreground": "#1a5b2c" } } },
                { "name": "Assignee", "$type": "SingleUserIssueCustomField", "value": { "name": "Bruno Costa", "login": "bruno" } },
                { "name": "Data de Início", "$type": "DateIssueCustomField", "value": 1_762_776_000_000_i64 },
                { "name": "Data SLA", "$type": "SimpleIssueCustomField", "value": 1_762_776_000_000_i64,
                  "projectCustomField": { "field": { "fieldType": { "id": "date and time" } } } },
                { "name": "Estimation", "$type": "PeriodIssueCustomField", "value": { "presentation": "2d" } },
                { "name": "% de IA", "$type": "SimpleIssueCustomField", "value": 15 },
                { "name": "Sprint", "$type": "MultiVersionIssueCustomField", "value": [] },
                { "name": "Movidesk", "$type": "SimpleIssueCustomField", "value": null }
            ],
            "comments": [
                { "id": "4-10", "text": "Também no CNPJ?\n<!-- dev-ia-worker -->", "created": 1_762_776_000_000_i64, "deleted": false, "author": { "login": "maria" } },
                { "id": "4-11", "text": "apagado", "deleted": true },
                { "id": "4-12", "text": "Feito.", "author": { "login": "paulo", "fullName": "Paulo" } }
            ]
        });
        let issue = parse_issue(&body, "https://youtrack.x.com", Some("paulo")).unwrap();
        assert_eq!(issue.url, "https://youtrack.x.com/issue/CLOUD-1");
        let fields: Vec<(&str, &str, IssueFieldKind)> = issue.fields.iter().map(|f| (f.name.as_str(), f.value.as_str(), f.kind)).collect();
        assert_eq!(
            fields,
            vec![
                ("State", "Em andamento", IssueFieldKind::State),
                ("Assignee", "Bruno Costa", IssueFieldKind::Assignee),
                ("Data de Início", "10/11/2025", IssueFieldKind::Other),
                ("Data SLA", date_time_text(1_762_776_000_000).unwrap().as_str(), IssueFieldKind::Other),
                ("Estimation", "2d", IssueFieldKind::Other),
                ("% de IA", "15", IssueFieldKind::Other),
            ],
            "vazios ficam de fora"
        );
        assert_eq!(issue.fields[0].color.as_ref().map(|c| c.foreground.as_str()), Some("#1a5b2c"));
        assert_eq!(issue.comments.len(), 2, "comentário apagado não aparece");
        let ids_and_mine: Vec<(&str, bool)> = issue.comments.iter().map(|c| (c.id.as_str(), c.is_mine)).collect();
        assert_eq!(ids_and_mine, [("4-10", false), ("4-12", true)], "só o do usuário do token é dele");
        assert!(parse_issue(&body, "https://youtrack.x.com", None).unwrap().comments.iter().all(|c| !c.is_mine), "sem o login, nenhum");
        assert_eq!(issue.comments[0].hidden_markers, "<!-- dev-ia-worker -->", "o marcador escondido fica guardado para a edição");
        assert_eq!(issue.comments[0].text, "Também no CNPJ?", "o marcador HTML some, como no YouTrack");
        assert_eq!(issue.comments[0].author.as_ref().map(|a| a.name.as_str()), Some("maria"), "sem nome completo, o login");
        assert_eq!(issue.tags, ["frontend"]);
    }

    #[test]
    fn user_search_skips_banned_users_and_uses_the_login_without_a_name() {
        let body = json!([
            { "login": "ana", "fullName": "Ana Lima" },
            { "login": "ex", "fullName": "Ex", "banned": true },
            { "login": "bot" }
        ]);
        let users: Vec<(String, String)> = parse_users(&body).into_iter().map(|user| (user.login, user.name)).collect();
        assert_eq!(users, [("ana".to_string(), "Ana Lima".to_string()), ("bot".to_string(), "bot".to_string())]);
        assert_eq!(html_comments("a <!-- x --> b <!-- y -->"), "<!-- x -->\n<!-- y -->");
    }

    #[test]
    fn dates_follow_the_language() {
        use crate::domain::locale::with_locale;
        assert_eq!(date_text(1_762_776_000_000).as_deref(), Some("10/11/2025"));
        assert_eq!(with_locale(Locale::En, || date_text(1_762_776_000_000)).as_deref(), Some("11/10/2025"));
    }
}
