//! Criação de repositório privado por pedido no chat. A autorização fica no ToolHub.
use super::{github, gitlab};
use crate::application::ports::{IntegrationAccess, ToolDefinition, ToolOutput};
use crate::domain::locale::tr;
use crate::domain::setup::IntegrationKind;
use crate::domain::tools::ToolAccess;
use reqwest::Method;
use serde_json::{json, Value};

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "create_repository".into(),
        description: tr(
            "Cria um repositório privado com README somente a pedido explícito do usuário. Omita namespace para a conta pessoal. Não envia arquivos nem abre MR ou PR.",
            "Creates a private repository with a README only on explicit user request. Omit namespace for a personal repository. Does not upload files or open a PR.",
        ).into(),
        summary: None,
        access: ToolAccess::Write,
        input_schema: json!({
            "type":"object", "additionalProperties":false, "required":["name"],
            "properties":{
                "name":{"type":"string","maxLength":100},
                "namespace":{"type":"string","description":tr("Organização do GitHub ou grupo do GitLab.", "GitHub organization or GitLab group.")},
                "description":{"type":"string","maxLength":350}
            }
        }),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    name: String,
    #[serde(default)]
    namespace: String,
    #[serde(default)]
    description: String,
}

fn valid_part(part: &str) -> bool {
    !part.is_empty() && part.len() <= 100 && !part.starts_with(['.', '-']) && !part.ends_with('.')
        && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

fn github_path<'a>(owner: &'a str, login: &str) -> Vec<&'a str> {
    if owner.is_empty() || owner.eq_ignore_ascii_case(login) {
        vec!["user", "repos"]
    } else {
        vec!["orgs", owner, "repos"]
    }
}

pub async fn create(kind: IntegrationKind, access: &IntegrationAccess, arguments: Value) -> Result<ToolOutput, String> {
    let invalid = || tr("Confira o nome, o grupo e a descrição do repositório.", "Check the repository name, group and description.").to_string();
    let project: Project = serde_json::from_value(arguments).map_err(|_| invalid())?;
    let owner = project.namespace.trim().trim_start_matches('@');
    if !valid_part(&project.name) || project.name.ends_with(".git") || project.description.len() > 350
        || (!project.namespace.is_empty() && !owner.split('/').all(valid_part))
        || (kind == IntegrationKind::Github && owner.contains('/'))
    {
        return Err(invalid());
    }
    let client = reqwest::Client::builder().user_agent("Orquestra").timeout(std::time::Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())?;
    let (response, path, url) = match kind {
        IntegrationKind::Github => {
            let api = github::Api { client: &client, access };
            let error = |e| match e { github::CallError::Network(s) | github::CallError::Service(s) => s };
            let login = if owner.is_empty() { String::new() } else {
                api.get_json(&["user"], &[]).await.map_err(error)?["login"].as_str().ok_or_else(invalid)?.to_owned()
            };
            let body = json!({"name":project.name,"description":project.description,"private":true,"auto_init":true});
            let response = api.send(Method::POST, &github_path(owner, &login), &[], Some(body)).await.map_err(error)?;
            (response, "full_name", "html_url")
        }
        IntegrationKind::Gitlab => {
            let api = gitlab::Api { client: &client, access };
            let error = |e| match e { gitlab::CallError::Network(s) | gitlab::CallError::Service(s) => s };
            let mut body = json!({"name":project.name,"path":project.name,"description":project.description,
                "visibility":"private","initialize_with_readme":true});
            if !owner.is_empty() {
                let ns = api.get_json(&["namespaces", owner], &[]).await.map_err(error)?;
                if ns["full_path"] != owner { return Err(invalid()); }
                body["namespace_id"] = ns["id"].as_u64().ok_or_else(invalid)?.into();
            }
            let response = api.send(Method::POST, &["projects"], &[], Some(body)).await.map_err(error)?;
            (response, "path_with_namespace", "web_url")
        }
        _ => return Err(invalid()),
    };
    let unconfirmed = || tr("Confira o projeto no servidor antes de repetir. A resposta não pôde ser confirmada.",
        "Check the project on the server before retrying. The response could not be confirmed.").to_string();
    let data: Value = response.json().await.map_err(|_| unconfirmed())?;
    if !data[path].is_string() || !data[url].is_string() { return Err(unconfirmed()); }
    Ok(ToolOutput::text(json!({"project":data[path],"url":data[url],"default_branch":data["default_branch"]}).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_login_is_not_an_organization() {
        for owner in ["", "ana", "ANA"] {
            assert_eq!(github_path(owner, "Ana"), ["user", "repos"]);
        }
        assert_eq!(github_path("team", "Ana"), ["orgs", "team", "repos"]);
        for invalid in ["..", ".git", "a/b", "demo?", "-x"] { assert!(!valid_part(invalid)); }
    }
}
