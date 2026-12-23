//! Ferramentas do GitLab, feitas no Orquestra sobre a API REST v4: o GitLab da empresa (14.9) não tem servidor MCP.
//! As respostas trazem só os campos úteis ao agente, para não gastar contexto com o JSON inteiro da API.
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::http_client;
use crate::application::ports::{IntegrationAccess, ToolDefinition, ToolOutput, ToolSource};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::merge_request::draft_title;
use crate::domain::setup::IntegrationKind;
use crate::domain::tools::ToolAccess;

const TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_LIMIT: u32 = 20;
const MAX_LIMIT: u32 = 100;
/// Teto do diff e dos arquivos devolvidos: o resto é cortado com aviso.
const MAX_TEXT_CHARS: usize = 60_000;

const SEARCH_PROJECTS: &str = "search_projects";
const LIST_MERGE_REQUESTS: &str = "list_merge_requests";
const GET_MERGE_REQUEST: &str = "get_merge_request";
const GET_MERGE_REQUEST_CHANGES: &str = "get_merge_request_changes";
const LIST_MERGE_REQUEST_NOTES: &str = "list_merge_request_notes";
const ADD_MERGE_REQUEST_NOTE: &str = "add_merge_request_note";
const LIST_MERGE_REQUEST_DISCUSSIONS: &str = "list_merge_request_discussions";
const REPLY_TO_MERGE_REQUEST_DISCUSSION: &str = "reply_to_merge_request_discussion";
const RESOLVE_MERGE_REQUEST_DISCUSSION: &str = "resolve_merge_request_discussion";
const LIST_PIPELINES: &str = "list_pipelines";
const CREATE_MERGE_REQUEST: &str = "create_merge_request";
const UPDATE_MERGE_REQUEST: &str = "update_merge_request";
const GET_FILE: &str = "get_file";

pub struct GitlabTools {
    client: Client,
}

impl GitlabTools {
    pub fn new() -> Self {
        Self { client: http_client(TIMEOUT) }
    }
}

#[async_trait]
impl ToolSource for GitlabTools {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::Gitlab
    }

    async fn list_tools(&self, _: &IntegrationAccess) -> Result<Vec<ToolDefinition>, String> {
        Ok(definitions())
    }

    async fn call_tool(&self, access: &IntegrationAccess, name: &str, arguments: Value) -> Result<ToolOutput, String> {
        if name == "create_repository" {
            return super::projects::create(self.kind(), access, arguments).await;
        }
        let api = Api { client: &self.client, access };
        let result = match name {
            SEARCH_PROJECTS => search_projects(&api, arguments).await,
            LIST_MERGE_REQUESTS => list_merge_requests(&api, arguments).await,
            GET_MERGE_REQUEST => get_merge_request(&api, arguments).await,
            GET_MERGE_REQUEST_CHANGES => get_merge_request_changes(&api, arguments).await,
            LIST_MERGE_REQUEST_NOTES => list_merge_request_notes(&api, arguments).await,
            ADD_MERGE_REQUEST_NOTE => add_merge_request_note(&api, arguments).await,
            LIST_MERGE_REQUEST_DISCUSSIONS => list_merge_request_discussions(&api, arguments).await,
            REPLY_TO_MERGE_REQUEST_DISCUSSION => reply_to_merge_request_discussion(&api, arguments).await,
            RESOLVE_MERGE_REQUEST_DISCUSSION => resolve_merge_request_discussion(&api, arguments).await,
            LIST_PIPELINES => list_pipelines(&api, arguments).await,
            CREATE_MERGE_REQUEST => create_merge_request(&api, arguments).await,
            UPDATE_MERGE_REQUEST => update_merge_request(&api, arguments).await,
            GET_FILE => get_file(&api, arguments).await,
            _ => {
                let message = match locale() {
                    Locale::PtBr => format!("A ferramenta '{name}' não existe no GitLab."),
                    Locale::En => format!("The tool '{name}' does not exist in GitLab."),
                };
                return Ok(ToolOutput::error(message));
            }
        };
        match result {
            Ok(output) => Ok(output),
            Err(CallError::Service(message)) => Ok(ToolOutput::error(message)),
            Err(CallError::Network(message)) => Err(message),
        }
    }
}

/// Lista de ferramentas com os schemas dos argumentos, no idioma em uso (os modelos leem as descrições).
fn definitions() -> Vec<ToolDefinition> {
    let project = json!({
        "type": "string",
        "description": tr("Projeto: caminho completo (grupo/projeto) ou id numérico.", "Project: full path (group/project) or numeric id."),
    });
    let iid = json!({
        "type": "integer",
        "description": tr("Número do merge request no projeto (o !123).", "Merge request number in the project (the !123)."),
    });
    let limit_description = match locale() {
        Locale::PtBr => format!("Máximo de itens (padrão {DEFAULT_LIMIT})."),
        Locale::En => format!("Maximum number of items (default {DEFAULT_LIMIT})."),
    };
    let limit = json!({ "type": "integer", "minimum": 1, "maximum": MAX_LIMIT, "description": limit_description });
    let merge_request = json!({ "type": "object", "properties": { "project": project, "iid": iid }, "required": ["project", "iid"] });
    let discussion_id = json!({
        "type": "string",
        "description": tr(
            "Id da thread (o `id` que list_merge_request_discussions devolve).",
            "Thread id (the `id` returned by list_merge_request_discussions).",
        ),
    });
    let markdown_description = json!({ "type": "string", "description": tr("Descrição (Markdown).", "Description (Markdown).") });
    let tool = |name: &str, description: &str, access: ToolAccess, schema: Value| ToolDefinition {
        name: name.to_string(),
        description: description.to_string(),
        summary: None,
        input_schema: schema,
        access,
    };
    vec![
        super::projects::definition(),
        tool(
            SEARCH_PROJECTS,
            tr(
                "Busca projetos do GitLab pelo nome ou caminho. Devolve id, caminho, branch padrão e link.",
                "Searches GitLab projects by name or path. Returns id, path, default branch and link.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "search": { "type": "string", "description": tr("Parte do nome ou do caminho.", "Part of the name or path.") },
                "limit": limit,
            }, "required": ["search"] }),
        ),
        tool(
            LIST_MERGE_REQUESTS,
            tr(
                "Lista merge requests. Sem projeto, busca em todo o GitLab pelo escopo (atribuídos ao usuário, criados por ele ou \
                 todos); com projeto, lista os do projeto.",
                "Lists merge requests. Without a project, searches all of GitLab by scope (assigned to the user, created by them \
                 or all); with a project, lists the project's merge requests.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project,
                "scope": {
                    "type": "string",
                    "enum": ["assigned_to_me", "created_by_me", "all"],
                    "description": tr(
                        "Padrão: assigned_to_me sem projeto, all com projeto.",
                        "Default: assigned_to_me without a project, all with a project.",
                    ),
                },
                "state": {
                    "type": "string",
                    "enum": ["opened", "merged", "closed", "all"],
                    "description": tr("Padrão: opened.", "Default: opened."),
                },
                "search": { "type": "string", "description": tr("Texto no título ou na descrição.", "Text in the title or description.") },
                "limit": limit,
            } }),
        ),
        tool(
            GET_MERGE_REQUEST,
            tr(
                "Detalhes de um merge request: descrição, branches, situação do merge, conflitos, pipeline e rótulos.",
                "Details of a merge request: description, branches, merge status, conflicts, pipeline and labels.",
            ),
            ToolAccess::Read,
            merge_request.clone(),
        ),
        tool(
            GET_MERGE_REQUEST_CHANGES,
            tr("Arquivos alterados e o diff de um merge request.", "Changed files and the diff of a merge request."),
            ToolAccess::Read,
            merge_request.clone(),
        ),
        tool(
            LIST_MERGE_REQUEST_NOTES,
            tr(
                "Comentários de um merge request (sem as notas automáticas do sistema).",
                "Comments of a merge request (without the automatic system notes).",
            ),
            ToolAccess::Read,
            merge_request,
        ),
        tool(
            LIST_MERGE_REQUEST_DISCUSSIONS,
            tr(
                "Threads de revisão de um merge request (as de linha de código e as gerais), com o id, se está resolvida, o arquivo e a \
                 linha e as respostas. Use para tratar os apontamentos de uma revisão.",
                "Review threads of a merge request (on code lines and general ones), with the id, whether it is resolved, the file and \
                 line, and the replies. Use it to handle the comments of a review.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid,
                "only_unresolved": {
                    "type": "boolean",
                    "description": tr(
                        "Só as que ainda podem ser resolvidas e não foram. Padrão: false.",
                        "Only the ones that can still be resolved and were not. Default: false.",
                    ),
                },
            }, "required": ["project", "iid"] }),
        ),
        tool(
            REPLY_TO_MERGE_REQUEST_DISCUSSION,
            tr(
                "Responde dentro de uma thread de um merge request, em nome do usuário do token. Para responder a um apontamento de \
                 revisão, use esta (e não add_merge_request_note, que abre um comentário solto).",
                "Replies inside a merge request thread, on behalf of the token's user. To reply to a review comment, use this one \
                 (and not add_merge_request_note, which opens a standalone comment).",
            ),
            ToolAccess::Write,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid, "discussion_id": discussion_id,
                "body": { "type": "string", "description": tr("Texto da resposta (Markdown).", "Reply text (Markdown).") },
            }, "required": ["project", "iid", "discussion_id", "body"] }),
        ),
        tool(
            RESOLVE_MERGE_REQUEST_DISCUSSION,
            tr(
                "Marca uma thread de um merge request como resolvida (ou a reabre), em nome do usuário do token.",
                "Marks a merge request thread as resolved (or reopens it), on behalf of the token's user.",
            ),
            ToolAccess::Write,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid, "discussion_id": discussion_id,
                "resolved": {
                    "type": "boolean",
                    "description": tr("true resolve, false reabre. Padrão: true.", "true resolves, false reopens. Default: true."),
                },
            }, "required": ["project", "iid", "discussion_id"] }),
        ),
        tool(
            ADD_MERGE_REQUEST_NOTE,
            tr(
                "Publica um comentário solto num merge request, em nome do usuário do token. Para responder a uma thread, use \
                 reply_to_merge_request_discussion.",
                "Posts a standalone comment on a merge request, on behalf of the token's user. To reply to a thread, use \
                 reply_to_merge_request_discussion.",
            ),
            ToolAccess::Write,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid,
                "body": { "type": "string", "description": tr("Texto do comentário (Markdown).", "Comment text (Markdown).") },
            }, "required": ["project", "iid", "body"] }),
        ),
        tool(
            CREATE_MERGE_REQUEST,
            tr(
                "Abre um merge request da branch de origem para a de destino, em nome do usuário do token. Por padrão abre como \
                 rascunho (Draft) e atribuído ao usuário do token. Se a branch já tiver um MR aberto, não cria outro: devolve o \
                 existente (para mudar o texto dele, use update_merge_request).",
                "Opens a merge request from the source branch to the target branch, on behalf of the token's user. By default it \
                 opens as a draft (Draft) and assigned to the token's user. If the branch already has an open MR, it does not \
                 create another one: it returns the existing one (to change its text, use update_merge_request).",
            ),
            ToolAccess::Write,
            json!({ "type": "object", "properties": {
                "project": project,
                "source_branch": {
                    "type": "string",
                    "description": tr("Branch com as alterações (já enviada com push).", "Branch with the changes (already pushed)."),
                },
                "target_branch": {
                    "type": "string",
                    "description": tr(
                        "Branch de destino. Padrão: a branch padrão do projeto.",
                        "Target branch. Default: the project's default branch.",
                    ),
                },
                "title": { "type": "string" },
                "description": markdown_description,
                "draft": { "type": "boolean", "description": tr("Abrir como rascunho. Padrão: true.", "Open as a draft. Default: true.") },
                "assign_to_me": {
                    "type": "boolean",
                    "description": tr("Atribuir ao usuário do token. Padrão: true.", "Assign to the token's user. Default: true."),
                },
            }, "required": ["project", "source_branch", "title"] }),
        ),
        tool(
            UPDATE_MERGE_REQUEST,
            tr("Altera o título e/ou a descrição de um merge request.", "Changes the title and/or the description of a merge request."),
            ToolAccess::Write,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid, "title": { "type": "string" }, "description": markdown_description,
            }, "required": ["project", "iid"] }),
        ),
        tool(
            LIST_PIPELINES,
            tr(
                "Pipelines de um projeto, das mais recentes para as mais antigas.",
                "Pipelines of a project, from the most recent to the oldest.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project,
                "ref": { "type": "string", "description": tr("Branch ou tag.", "Branch or tag.") },
                "status": { "type": "string", "enum": ["running", "pending", "success", "failed", "canceled", "skipped", "manual", "created"] },
                "limit": limit,
            }, "required": ["project"] }),
        ),
        tool(
            GET_FILE,
            tr("Conteúdo de um arquivo do repositório numa branch, tag ou commit.", "Content of a repository file on a branch, tag or commit."),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project,
                "path": { "type": "string", "description": tr("Caminho do arquivo no repositório.", "File path in the repository.") },
                "ref": {
                    "type": "string",
                    "description": tr(
                        "Branch, tag ou commit. Padrão: a branch padrão do projeto.",
                        "Branch, tag or commit. Default: the project's default branch.",
                    ),
                },
            }, "required": ["project", "path"] }),
        ),
    ]
}

/// Falha de uma chamada: do serviço (vai ao agente) ou da rede.
pub(super) enum CallError {
    Service(String),
    Network(String),
}

/// Argumentos inválidos são erro do agente: voltam no resultado da ferramenta, para ele corrigir.
fn parse<T: DeserializeOwned>(arguments: Value) -> Result<T, CallError> {
    serde_json::from_value(arguments).map_err(|e| CallError::Service(format!("{} {e}", tr("Argumentos inválidos:", "Invalid arguments:"))))
}

/// Projeto como o agente mandar: caminho ou id, em texto ou número.
#[derive(Deserialize)]
#[serde(untagged)]
enum ProjectRef {
    Path(String),
    Id(u64),
}

impl ProjectRef {
    fn segment(&self) -> String {
        match self {
            ProjectRef::Path(path) => path.trim().trim_matches('/').to_string(),
            ProjectRef::Id(id) => id.to_string(),
        }
    }
}

#[derive(Deserialize)]
struct SearchProjects {
    search: String,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct ListMergeRequests {
    project: Option<ProjectRef>,
    scope: Option<String>,
    state: Option<String>,
    search: Option<String>,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct MergeRequestRef {
    project: ProjectRef,
    iid: u64,
}

#[derive(Deserialize)]
struct ListDiscussions {
    project: ProjectRef,
    iid: u64,
    #[serde(default)]
    only_unresolved: bool,
}

#[derive(Deserialize)]
struct ReplyToDiscussion {
    project: ProjectRef,
    iid: u64,
    discussion_id: String,
    body: String,
}

#[derive(Deserialize)]
struct ResolveDiscussion {
    project: ProjectRef,
    iid: u64,
    discussion_id: String,
    #[serde(default = "resolves_by_default")]
    resolved: bool,
}

fn resolves_by_default() -> bool {
    true
}

#[derive(Deserialize)]
struct AddNote {
    project: ProjectRef,
    iid: u64,
    body: String,
}

#[derive(Deserialize)]
struct CreateMergeRequest {
    project: ProjectRef,
    source_branch: String,
    target_branch: Option<String>,
    title: String,
    description: Option<String>,
    draft: Option<bool>,
    assign_to_me: Option<bool>,
}

#[derive(Deserialize)]
struct UpdateMergeRequest {
    project: ProjectRef,
    iid: u64,
    title: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct ListPipelines {
    project: ProjectRef,
    #[serde(rename = "ref")]
    git_ref: Option<String>,
    status: Option<String>,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct GetFile {
    project: ProjectRef,
    path: String,
    #[serde(rename = "ref")]
    git_ref: Option<String>,
}

/// API REST v4 do GitLab com o token da integração.
pub(super) struct Api<'a> {
    pub(super) client: &'a Client,
    pub(super) access: &'a IntegrationAccess,
}

impl Api<'_> {
    /// `<url>/api/v4/<segmentos>`: cada segmento é codificado inteiro (o caminho `grupo/projeto` vira `grupo%2Fprojeto`).
    fn url(&self, segments: &[&str]) -> Result<Url, CallError> {
        let mut url = Url::parse(&self.access.base_url)
            .map_err(|e| CallError::Service(format!("{} {e}", tr("Endereço do GitLab inválido:", "Invalid GitLab address:"))))?;
        url.path_segments_mut()
            .map_err(|_| CallError::Service(tr("Endereço do GitLab inválido.", "Invalid GitLab address.").into()))?
            .pop_if_empty()
            .extend(["api", "v4"])
            .extend(segments);
        Ok(url)
    }

    pub(super) async fn send(
        &self,
        method: Method,
        segments: &[&str],
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<reqwest::Response, CallError> {
        let mut request = self.client.request(method, self.url(segments)?).header("PRIVATE-TOKEN", &self.access.token).query(query);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|e| {
            CallError::Network(match locale() {
                Locale::PtBr => format!("Não foi possível falar com o GitLab ({e})."),
                Locale::En => format!("Could not reach GitLab ({e})."),
            })
        })?;
        match response.status() {
            status if status.is_success() => Ok(response),
            StatusCode::UNAUTHORIZED => Err(CallError::Service(
                tr(
                    "O GitLab recusou o token. Conecte-o de novo em Configurações > Integrações.",
                    "GitLab rejected the token. Connect it again in Settings > Integrations.",
                )
                .into(),
            )),
            StatusCode::FORBIDDEN => Err(CallError::Service(
                tr(
                    "O usuário do token não tem permissão para isso no GitLab.",
                    "The token's user does not have permission for this in GitLab.",
                )
                .into(),
            )),
            StatusCode::NOT_FOUND => Err(CallError::Service(
                tr(
                    "Não encontrado no GitLab (confira o projeto, o número ou o caminho).",
                    "Not found in GitLab (check the project, the number or the path).",
                )
                .into(),
            )),
            status => {
                let detail = response.text().await.unwrap_or_default();
                let message = match locale() {
                    Locale::PtBr => format!("O GitLab respondeu com erro (HTTP {}): {}", status.as_u16(), truncate(&detail, 300)),
                    Locale::En => format!("GitLab responded with an error (HTTP {}): {}", status.as_u16(), truncate(&detail, 300)),
                };
                Err(CallError::Service(message))
            }
        }
    }

    pub(super) async fn get_json(&self, segments: &[&str], query: &[(&str, String)]) -> Result<Value, CallError> {
        let response = self.send(Method::GET, segments, query, None).await?;
        let unexpected = tr("Resposta inesperada do GitLab:", "Unexpected response from GitLab:");
        response.json().await.map_err(|e| CallError::Service(format!("{unexpected} {e}")))
    }
}

fn limit(requested: Option<u32>) -> String {
    requested.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT).to_string()
}

fn json_output(value: Value) -> ToolOutput {
    ToolOutput::text(serde_json::to_string_pretty(&value).unwrap_or_default())
}

async fn search_projects(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: SearchProjects = parse(arguments)?;
    let query = [
        ("search", args.search),
        ("simple", "true".into()),
        ("order_by", "last_activity_at".into()),
        ("per_page", limit(args.limit)),
    ];
    let projects = api.get_json(&["projects"], &query).await?;
    Ok(json_output(Value::Array(
        as_list(&projects)
            .map(|p| {
                json!({ "id": p["id"], "path": p["path_with_namespace"], "defaultBranch": p["default_branch"], "url": p["web_url"] })
            })
            .collect(),
    )))
}

async fn list_merge_requests(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ListMergeRequests = parse(arguments)?;
    let project = args.project.map(|p| p.segment());
    let default_scope = if project.is_some() { "all" } else { "assigned_to_me" };
    let mut query = vec![
        ("scope", args.scope.unwrap_or_else(|| default_scope.into())),
        ("state", args.state.unwrap_or_else(|| "opened".into())),
        ("order_by", "updated_at".into()),
        ("per_page", limit(args.limit)),
    ];
    if let Some(search) = args.search.filter(|s| !s.trim().is_empty()) {
        query.push(("search", search));
    }
    let list = match &project {
        Some(project) => api.get_json(&["projects", project, "merge_requests"], &query).await?,
        None => api.get_json(&["merge_requests"], &query).await?,
    };
    Ok(json_output(Value::Array(as_list(&list).map(merge_request_summary).collect())))
}

async fn get_merge_request(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: MergeRequestRef = parse(arguments)?;
    let iid = args.iid.to_string();
    let mr = api.get_json(&["projects", &args.project.segment(), "merge_requests", &iid], &[]).await?;
    let mut detail = merge_request_summary(&mr);
    let extra = json!({
        "description": mr["description"],
        "labels": mr["labels"],
        "mergeStatus": mr["merge_status"],
        "hasConflicts": mr["has_conflicts"],
        "pipeline": mr["head_pipeline"].as_object().map(|p| json!({ "id": p["id"], "status": p["status"], "url": p["web_url"] })),
        "createdAt": mr["created_at"],
        "mergedAt": mr["merged_at"],
        "changesCount": mr["changes_count"],
        "comments": mr["user_notes_count"],
    });
    detail.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    Ok(json_output(detail))
}

async fn get_merge_request_changes(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: MergeRequestRef = parse(arguments)?;
    let iid = args.iid.to_string();
    let mr = api.get_json(&["projects", &args.project.segment(), "merge_requests", &iid, "changes"], &[]).await?;
    let mut text = String::new();
    for change in as_list(&mr["changes"]) {
        let (old_path, new_path) = (change["old_path"].as_str().unwrap_or_default(), change["new_path"].as_str().unwrap_or_default());
        let kind = if change["new_file"] == true {
            tr("novo", "new")
        } else if change["deleted_file"] == true {
            tr("apagado", "deleted")
        } else if change["renamed_file"] == true {
            tr("renomeado", "renamed")
        } else {
            tr("alterado", "modified")
        };
        let header = if old_path == new_path { new_path.to_string() } else { format!("{old_path} → {new_path}") };
        text.push_str(&format!("### {header} ({kind})\n{}\n", change["diff"].as_str().unwrap_or_default()));
    }
    if text.is_empty() {
        text = tr("Sem alterações.", "No changes.").into();
    }
    Ok(ToolOutput::text(truncate(&text, MAX_TEXT_CHARS)))
}

async fn list_merge_request_notes(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: MergeRequestRef = parse(arguments)?;
    let iid = args.iid.to_string();
    let query = [("sort", "asc".to_string()), ("order_by", "created_at".into()), ("per_page", MAX_LIMIT.to_string())];
    let notes = api.get_json(&["projects", &args.project.segment(), "merge_requests", &iid, "notes"], &query).await?;
    Ok(json_output(Value::Array(
        as_list(&notes)
            .filter(|n| n["system"] != true)
            .map(|n| json!({ "author": n["author"]["username"], "body": n["body"], "createdAt": n["created_at"], "resolved": n["resolved"] }))
            .collect(),
    )))
}

async fn add_merge_request_note(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: AddNote = parse(arguments)?;
    if args.body.trim().is_empty() {
        return Err(CallError::Service(tr("O comentário está vazio.", "The comment is empty.").into()));
    }
    let iid = args.iid.to_string();
    let segments = ["projects", &args.project.segment(), "merge_requests", &iid, "notes"];
    let response = api.send(Method::POST, &segments, &[], Some(json!({ "body": args.body }))).await?;
    let note: Value = response.json().await.unwrap_or_default();
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Comentário publicado no merge request !{iid} (nota {}).", note["id"]),
        Locale::En => format!("Comment posted on merge request !{iid} (note {}).", note["id"]),
    }))
}

async fn list_merge_request_discussions(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ListDiscussions = parse(arguments)?;
    let iid = args.iid.to_string();
    let discussions = api.get_json(&["projects", &args.project.segment(), "merge_requests", &iid, "discussions"], &[("per_page", MAX_LIMIT.to_string())]).await?;
    let threads: Vec<Value> = as_list(&discussions)
        .filter_map(discussion_summary)
        .filter(|thread| !args.only_unresolved || (thread["resolvable"] == true && thread["resolved"] != true))
        .collect();
    Ok(json_output(Value::Array(threads)))
}

/// Uma thread como o agente precisa: id, situação, onde está no código e as respostas. As notas do sistema ficam de fora.
fn discussion_summary(discussion: &Value) -> Option<Value> {
    let notes: Vec<&Value> = as_list(&discussion["notes"]).filter(|note| note["system"] != true).collect();
    let first = notes.first()?;
    // A thread está resolvida quando todas as notas que podem ser resolvidas estão.
    let resolvable = notes.iter().any(|note| note["resolvable"] == true);
    let resolved = resolvable && notes.iter().filter(|note| note["resolvable"] == true).all(|note| note["resolved"] == true);
    let position = &first["position"];
    let file = position["new_path"].as_str().or_else(|| position["old_path"].as_str());
    let line = position["new_line"].as_u64().or_else(|| position["old_line"].as_u64());
    Some(json!({
        "id": discussion["id"],
        "resolvable": resolvable,
        "resolved": resolved,
        "file": file,
        "line": line,
        "notes": notes.iter().map(|note| json!({ "author": note["author"]["username"], "body": note["body"], "createdAt": note["created_at"] })).collect::<Vec<_>>(),
    }))
}

async fn reply_to_merge_request_discussion(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ReplyToDiscussion = parse(arguments)?;
    if args.body.trim().is_empty() {
        return Err(CallError::Service(tr("A resposta está vazia.", "The reply is empty.").into()));
    }
    let iid = args.iid.to_string();
    let discussion = args.discussion_id.trim();
    let segments = ["projects", &args.project.segment(), "merge_requests", &iid, "discussions", discussion, "notes"];
    api.send(Method::POST, &segments, &[], Some(json!({ "body": args.body }))).await?;
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Resposta publicada na thread {discussion} do merge request !{iid}."),
        Locale::En => format!("Reply posted on thread {discussion} of merge request !{iid}."),
    }))
}

async fn resolve_merge_request_discussion(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ResolveDiscussion = parse(arguments)?;
    let iid = args.iid.to_string();
    let segments = ["projects", &args.project.segment(), "merge_requests", &iid, "discussions", args.discussion_id.trim()];
    api.send(Method::PUT, &segments, &[("resolved", args.resolved.to_string())], None).await?;
    let discussion = args.discussion_id.trim();
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Thread {discussion} do merge request !{iid} {}.", if args.resolved { "resolvida" } else { "reaberta" }),
        Locale::En => format!("Thread {discussion} of merge request !{iid} {}.", if args.resolved { "resolved" } else { "reopened" }),
    }))
}

async fn create_merge_request(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: CreateMergeRequest = parse(arguments)?;
    let (project, source) = (args.project.segment(), args.source_branch.trim().to_string());
    if source.is_empty() || args.title.trim().is_empty() {
        return Err(CallError::Service(tr("Informe a branch de origem e o título.", "Provide the source branch and the title.").into()));
    }
    // Um MR por branch: repetir a entrega não abre outro.
    let query = [("source_branch", source.clone()), ("state", "opened".to_string())];
    let existing = api.get_json(&["projects", &project, "merge_requests"], &query).await?;
    if let Some(mr) = as_list(&existing).next() {
        let (iid, url) = (&mr["iid"], mr["web_url"].as_str().unwrap_or_default());
        return Ok(ToolOutput::text(match locale() {
            Locale::PtBr => format!("A branch {source} já tem o merge request !{iid} aberto ({url}): nenhum MR novo foi criado."),
            Locale::En => format!("The branch {source} already has merge request !{iid} open ({url}): no new MR was created."),
        }));
    }
    let target = match args.target_branch.filter(|t| !t.trim().is_empty()) {
        Some(target) => target.trim().to_string(),
        None => default_branch(api, &project).await?,
    };
    let mut body = json!({
        "source_branch": source,
        "target_branch": target,
        "title": draft_title(&args.title, args.draft.unwrap_or(true)),
        "description": args.description.unwrap_or_default(),
    });
    if args.assign_to_me.unwrap_or(true) {
        let me = api.get_json(&["user"], &[]).await?;
        body["assignee_id"] = me["id"].clone();
    }
    let response = api.send(Method::POST, &["projects", &project, "merge_requests"], &[], Some(body)).await?;
    let mr: Value = response.json().await.unwrap_or_default();
    let (iid, url) = (&mr["iid"], mr["web_url"].as_str().unwrap_or_default());
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Merge request !{iid} aberto: {url}"),
        Locale::En => format!("Merge request !{iid} opened: {url}"),
    }))
}

/// Branch padrão do projeto (destino de um MR ou referência de um arquivo quando o agente não diz).
async fn default_branch(api: &Api<'_>, project: &str) -> Result<String, CallError> {
    let info = api.get_json(&["projects", project], &[]).await?;
    let branch = info["default_branch"].as_str();
    let missing = || CallError::Service(tr("O projeto não tem branch padrão.", "The project has no default branch.").into());
    branch.map(str::to_string).ok_or_else(missing)
}

async fn update_merge_request(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: UpdateMergeRequest = parse(arguments)?;
    let mut body = serde_json::Map::new();
    if let Some(title) = args.title.filter(|t| !t.trim().is_empty()) {
        body.insert("title".into(), Value::String(title.trim().to_string()));
    }
    if let Some(description) = args.description {
        body.insert("description".into(), Value::String(description));
    }
    if body.is_empty() {
        let nothing_to_change = tr("Informe o título ou a descrição a alterar.", "Provide the title or the description to change.");
        return Err(CallError::Service(nothing_to_change.into()));
    }
    let iid = args.iid.to_string();
    let response = api.send(Method::PUT, &["projects", &args.project.segment(), "merge_requests", &iid], &[], Some(Value::Object(body))).await?;
    let mr: Value = response.json().await.unwrap_or_default();
    let url = mr["web_url"].as_str().unwrap_or_default();
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Merge request !{iid} alterado: {url}"),
        Locale::En => format!("Merge request !{iid} updated: {url}"),
    }))
}

async fn list_pipelines(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ListPipelines = parse(arguments)?;
    let mut query = vec![("order_by", "id".to_string()), ("sort", "desc".into()), ("per_page", limit(args.limit))];
    query.extend(args.git_ref.map(|r| ("ref", r)));
    query.extend(args.status.map(|s| ("status", s)));
    let pipelines = api.get_json(&["projects", &args.project.segment(), "pipelines"], &query).await?;
    Ok(json_output(Value::Array(
        as_list(&pipelines)
            .map(|p| json!({ "id": p["id"], "status": p["status"], "ref": p["ref"], "sha": p["sha"].as_str().map(|s| &s[..s.len().min(8)]), "url": p["web_url"], "createdAt": p["created_at"] }))
            .collect(),
    )))
}

async fn get_file(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: GetFile = parse(arguments)?;
    let project = args.project.segment();
    let git_ref = match args.git_ref.filter(|r| !r.trim().is_empty()) {
        Some(git_ref) => git_ref,
        None => default_branch(api, &project).await?,
    };
    let path = args.path.trim().trim_start_matches('/');
    let response = api.send(Method::GET, &["projects", &project, "repository", "files", path, "raw"], &[("ref", git_ref)], None).await?;
    let content = response
        .text()
        .await
        .map_err(|e| CallError::Network(format!("{} {e}", tr("Falha ao ler o arquivo do GitLab:", "Failed to read the file from GitLab:"))))?;
    Ok(ToolOutput::text(truncate(&content, MAX_TEXT_CHARS)))
}

pub(super) fn as_list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn merge_request_summary(mr: &Value) -> Value {
    let usernames = |field: &str| Value::Array(as_list(&mr[field]).map(|u| u["username"].clone()).collect());
    json!({
        "reference": mr["references"]["full"],
        "projectId": mr["project_id"],
        "iid": mr["iid"],
        "title": mr["title"],
        "state": mr["state"],
        "draft": mr["draft"].as_bool().or(mr["work_in_progress"].as_bool()),
        "author": mr["author"]["username"],
        "assignees": usernames("assignees"),
        "reviewers": usernames("reviewers"),
        "sourceBranch": mr["source_branch"],
        "targetBranch": mr["target_branch"],
        "url": mr["web_url"],
        "updatedAt": mr["updated_at"],
    })
}

/// Corta textos longos sem partir caracteres, avisando o agente do corte.
fn truncate(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((cut, _)) => match locale() {
            Locale::PtBr => format!("{}\n\n[cortado: o texto passa de {max_chars} caracteres]", &text[..cut]),
            Locale::En => format!("{}\n\n[cut: the text exceeds {max_chars} characters]", &text[..cut]),
        },
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(base_url: &str) -> (Client, IntegrationAccess) {
        (Client::new(), IntegrationAccess { base_url: base_url.into(), token: "t".into() })
    }

    #[test]
    fn urls_encode_paths_as_one_segment() {
        let (client, access) = connection("https://gitlab.empresa.com.br");
        let api = Api { client: &client, access: &access };
        let url = api.url(&["projects", "grupo/sub/projeto", "repository", "files", "src/main.rs", "raw"]).ok().unwrap();
        assert_eq!(url.as_str(), "https://gitlab.empresa.com.br/api/v4/projects/grupo%2Fsub%2Fprojeto/repository/files/src%2Fmain.rs/raw");

        let (client, access) = connection("https://empresa.com.br/gitlab");
        let api = Api { client: &client, access: &access };
        assert_eq!(api.url(&["merge_requests"]).ok().unwrap().as_str(), "https://empresa.com.br/gitlab/api/v4/merge_requests");
    }

    #[test]
    fn only_publishing_tools_write() {
        let writes: Vec<String> = definitions().into_iter().filter(|d| d.access == ToolAccess::Write).map(|d| d.name).collect();
        assert_eq!(writes, ["create_repository", REPLY_TO_MERGE_REQUEST_DISCUSSION, RESOLVE_MERGE_REQUEST_DISCUSSION, ADD_MERGE_REQUEST_NOTE, CREATE_MERGE_REQUEST, UPDATE_MERGE_REQUEST]);
        assert!(definitions().iter().all(|d| d.input_schema["type"] == "object"));
    }

    #[test]
    fn projects_come_as_path_or_id_and_limits_are_clamped() {
        let args: MergeRequestRef = serde_json::from_value(json!({ "project": "/grupo/projeto/", "iid": 7 })).unwrap();
        assert_eq!(args.project.segment(), "grupo/projeto");
        let args: MergeRequestRef = serde_json::from_value(json!({ "project": 42, "iid": 7 })).unwrap();
        assert_eq!(args.project.segment(), "42");
        assert_eq!((limit(None), limit(Some(0)), limit(Some(500))), ("20".into(), "1".into(), "100".into()));
        assert!(parse::<MergeRequestRef>(json!({ "project": "x" })).is_err());
    }

    #[test]
    fn summaries_keep_the_useful_fields() {
        let mr = json!({
            "iid": 12, "project_id": 3, "title": "Ajuste", "state": "opened", "work_in_progress": true,
            "references": { "full": "grupo/projeto!12" }, "author": { "username": "ana" },
            "assignees": [{ "username": "bia" }], "reviewers": [], "source_branch": "fix/x", "target_branch": "master",
            "web_url": "https://g/x", "updated_at": "2026-12-10", "description": "longa",
        });
        let summary = merge_request_summary(&mr);
        assert_eq!((summary["reference"].as_str(), summary["draft"].as_bool()), (Some("grupo/projeto!12"), Some(true)));
        assert_eq!(summary["assignees"], json!(["bia"]));
        assert!(summary.get("description").is_none(), "a lista não traz a descrição");
    }

    #[test]
    fn threads_keep_the_place_in_the_code_and_are_resolved_only_when_every_note_is() {
        let thread = json!({ "id": "abc", "notes": [
            { "system": false, "resolvable": true, "resolved": true, "body": "Faltou o teste", "author": { "username": "dev-ia" },
              "position": { "new_path": "src/a.ts", "new_line": 12, "old_path": "src/a.ts", "old_line": null } },
            { "system": false, "resolvable": true, "resolved": false, "body": "Vou ver", "author": { "username": "ana" } },
            { "system": true, "body": "changed this line", "author": { "username": "ana" } },
        ] });
        let summary = discussion_summary(&thread).unwrap();
        assert_eq!((summary["id"].as_str(), summary["file"].as_str(), summary["line"].as_u64()), (Some("abc"), Some("src/a.ts"), Some(12)));
        assert_eq!((summary["resolvable"].as_bool(), summary["resolved"].as_bool()), (Some(true), Some(false)));
        assert_eq!(summary["notes"].as_array().map(Vec::len), Some(2), "a nota do sistema sai");
        assert!(discussion_summary(&json!({ "id": "s", "notes": [{ "system": true, "body": "x" }] })).is_none());
        let resolve: ResolveDiscussion = serde_json::from_value(json!({ "project": "g/p", "iid": 1, "discussion_id": "abc" })).unwrap();
        assert!(resolve.resolved, "sem dizer, resolve");
    }

    #[test]
    fn long_texts_are_cut_on_a_character_boundary() {
        assert_eq!(truncate("ação", 10), "ação");
        assert!(truncate("ãããã", 2).starts_with("ãã\n\n[cortado"));
    }

    #[test]
    fn descriptions_follow_the_language_and_names_and_schemas_do_not() {
        use crate::domain::locale::with_locale;
        let (portuguese, english) = (definitions(), with_locale(Locale::En, definitions));
        let search = portuguese.iter().position(|tool| tool.name == SEARCH_PROJECTS).unwrap();
        let names = |tools: &[ToolDefinition]| tools.iter().map(|tool| tool.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&portuguese), names(&english));
        assert!(portuguese[search].description.starts_with("Busca projetos do GitLab"));
        assert!(english[search].description.starts_with("Searches GitLab projects"));
        let schema_keys = |tool: &ToolDefinition| tool.input_schema["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert!(portuguese.iter().zip(&english).all(|(pt, en)| schema_keys(pt) == schema_keys(en) && pt.access == en.access));
        assert_eq!(english[search].input_schema["properties"]["search"]["description"], "Part of the name or path.");
        assert!(with_locale(Locale::En, || truncate("abc", 1)).ends_with("[cut: the text exceeds 1 characters]"));
    }
}
