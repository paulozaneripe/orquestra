//! Ferramentas do GitHub (github.com ou Enterprise Server), feitas no Orquestra sobre a API REST v3 e, para as threads de
//! revisão (responder, resolver), sobre o GraphQL. Os nomes são os das ferramentas do GitLab: o pull request faz o papel
//! do merge request e o `iid` é o número dele. As respostas trazem só os campos úteis ao agente.
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::http_client;
use crate::application::ports::{IntegrationAccess, ToolDefinition, ToolOutput, ToolSource};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::setup::{github_api_url, github_graphql_url, IntegrationKind};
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

/// Threads de revisão de um pull request (o REST não diz se estão resolvidas nem dá o id para resolver).
const REVIEW_THREADS_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, name: $name) { \
     pullRequest(number: $number) { reviewThreads(first: 100) { nodes { id isResolved path line originalLine \
     comments(first: 50) { nodes { author { login } body createdAt } } } } } } }";

pub struct GithubTools {
    client: Client,
}

impl GithubTools {
    pub fn new() -> Self {
        Self { client: http_client(TIMEOUT) }
    }
}

#[async_trait]
impl ToolSource for GithubTools {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::Github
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
                    Locale::PtBr => format!("A ferramenta '{name}' não existe no GitHub."),
                    Locale::En => format!("The tool '{name}' does not exist in GitHub."),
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
        "description": tr("Repositório: dono/nome (ex.: empresa/app).", "Repository: owner/name (e.g. company/app)."),
    });
    let iid = json!({
        "type": "integer",
        "description": tr("Número do pull request no repositório (o #123).", "Pull request number in the repository (the #123)."),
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
                "Busca repositórios do GitHub pelo nome. Devolve o caminho (dono/nome), a branch padrão e o link.",
                "Searches GitHub repositories by name. Returns the path (owner/name), default branch and link.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "search": { "type": "string", "description": tr("Parte do nome.", "Part of the name.") },
                "limit": limit,
            }, "required": ["search"] }),
        ),
        tool(
            LIST_MERGE_REQUESTS,
            tr(
                "Lista pull requests (o merge request do GitHub). Sem repositório, busca os do usuário pelo escopo (atribuídos a ele, \
                 criados por ele ou em que ele participa); com repositório, lista os do repositório.",
                "Lists pull requests (GitHub's merge requests). Without a repository, searches the user's ones by scope (assigned to \
                 them, created by them or involving them); with a repository, lists the repository's pull requests.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project,
                "scope": {
                    "type": "string",
                    "enum": ["assigned_to_me", "created_by_me", "all"],
                    "description": tr(
                        "Padrão: assigned_to_me sem repositório, all com repositório.",
                        "Default: assigned_to_me without a repository, all with a repository.",
                    ),
                },
                "state": {
                    "type": "string",
                    "enum": ["opened", "merged", "closed", "all"],
                    "description": tr("Padrão: opened.", "Default: opened."),
                },
                "search": {
                    "type": "string",
                    "description": tr("Texto no título ou na descrição.", "Text in the title or description."),
                },
                "limit": limit,
            } }),
        ),
        tool(
            GET_MERGE_REQUEST,
            tr(
                "Detalhes de um pull request: descrição, branches, situação do merge, conflitos, a última execução do Actions e \
                 rótulos.",
                "Details of a pull request: description, branches, merge status, conflicts, the latest Actions run and labels.",
            ),
            ToolAccess::Read,
            merge_request.clone(),
        ),
        tool(
            GET_MERGE_REQUEST_CHANGES,
            tr("Arquivos alterados e o diff de um pull request.", "Changed files and the diff of a pull request."),
            ToolAccess::Read,
            merge_request.clone(),
        ),
        tool(
            LIST_MERGE_REQUEST_NOTES,
            tr(
                "Comentários gerais de um pull request e os textos das revisões (as threads de linha de código vêm em \
                 list_merge_request_discussions).",
                "General comments of a pull request and the review texts (the code line threads come from \
                 list_merge_request_discussions).",
            ),
            ToolAccess::Read,
            merge_request,
        ),
        tool(
            LIST_MERGE_REQUEST_DISCUSSIONS,
            tr(
                "Threads de revisão de um pull request (as de linha de código), com o id, se está resolvida, o arquivo e a linha e \
                 as respostas. Use para tratar os apontamentos de uma revisão.",
                "Review threads of a pull request (on code lines), with the id, whether it is resolved, the file and line, and the \
                 replies. Use it to handle the comments of a review.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid,
                "only_unresolved": {
                    "type": "boolean",
                    "description": tr("Só as que não foram resolvidas. Padrão: false.", "Only the unresolved ones. Default: false."),
                },
            }, "required": ["project", "iid"] }),
        ),
        tool(
            REPLY_TO_MERGE_REQUEST_DISCUSSION,
            tr(
                "Responde dentro de uma thread de revisão de um pull request, em nome do usuário do token. Para responder a um \
                 apontamento de revisão, use esta (e não add_merge_request_note, que abre um comentário solto).",
                "Replies inside a pull request review thread, on behalf of the token's user. To reply to a review comment, use this \
                 one (and not add_merge_request_note, which opens a standalone comment).",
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
                "Marca uma thread de revisão de um pull request como resolvida (ou a reabre), em nome do usuário do token.",
                "Marks a pull request review thread as resolved (or reopens it), on behalf of the token's user.",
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
                "Publica um comentário solto num pull request, em nome do usuário do token. Para responder a uma thread, use \
                 reply_to_merge_request_discussion.",
                "Posts a standalone comment on a pull request, on behalf of the token's user. To reply to a thread, use \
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
                "Abre um pull request da branch de origem para a de destino, em nome do usuário do token. Por padrão abre como \
                 rascunho (draft) e atribuído ao usuário do token. Se a branch já tiver um pull request aberto, não cria outro: \
                 devolve o existente (para mudar o texto dele, use update_merge_request).",
                "Opens a pull request from the source branch to the target branch, on behalf of the token's user. By default it \
                 opens as a draft and assigned to the token's user. If the branch already has an open pull request, it does not \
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
                        "Branch de destino. Padrão: a branch padrão do repositório.",
                        "Target branch. Default: the repository's default branch.",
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
            tr("Altera o título e/ou a descrição de um pull request.", "Changes the title and/or the description of a pull request."),
            ToolAccess::Write,
            json!({ "type": "object", "properties": {
                "project": project, "iid": iid, "title": { "type": "string" }, "description": markdown_description,
            }, "required": ["project", "iid"] }),
        ),
        tool(
            LIST_PIPELINES,
            tr(
                "Execuções do GitHub Actions de um repositório, das mais recentes para as mais antigas.",
                "GitHub Actions runs of a repository, from the most recent to the oldest.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project,
                "ref": { "type": "string", "description": tr("Branch.", "Branch.") },
                "status": {
                    "type": "string",
                    "enum": ["queued", "in_progress", "completed", "success", "failure", "cancelled", "skipped"],
                },
                "limit": limit,
            }, "required": ["project"] }),
        ),
        tool(
            GET_FILE,
            tr(
                "Conteúdo de um arquivo do repositório numa branch, tag ou commit.",
                "Content of a repository file on a branch, tag or commit.",
            ),
            ToolAccess::Read,
            json!({ "type": "object", "properties": {
                "project": project,
                "path": { "type": "string", "description": tr("Caminho do arquivo no repositório.", "File path in the repository.") },
                "ref": {
                    "type": "string",
                    "description": tr(
                        "Branch, tag ou commit. Padrão: a branch padrão do repositório.",
                        "Branch, tag or commit. Default: the repository's default branch.",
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

impl CallError {
    pub(super) fn into_message(self) -> String {
        match self {
            CallError::Service(message) | CallError::Network(message) => message,
        }
    }
}

/// Argumentos inválidos são erro do agente: voltam no resultado da ferramenta, para ele corrigir.
fn parse<T: DeserializeOwned>(arguments: Value) -> Result<T, CallError> {
    serde_json::from_value(arguments).map_err(|e| CallError::Service(format!("{} {e}", tr("Argumentos inválidos:", "Invalid arguments:"))))
}

/// Repositório `dono/nome`, como o GitHub o identifica.
pub(super) struct Repository {
    pub(super) owner: String,
    pub(super) name: String,
}

impl Repository {
    pub(super) fn parse(path: &str) -> Result<Self, CallError> {
        let path = path.trim().trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        match path.split_once('/') {
            Some((owner, name)) if !owner.is_empty() && !name.is_empty() && !name.contains('/') => {
                Ok(Self { owner: owner.to_string(), name: name.to_string() })
            }
            _ => Err(CallError::Service(match locale() {
                Locale::PtBr => format!("Repositório inválido: '{path}'. Informe dono/nome (ex.: empresa/app)."),
                Locale::En => format!("Invalid repository: '{path}'. Provide owner/name (e.g. company/app)."),
            })),
        }
    }

    fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    /// Segmentos `repos/<dono>/<nome>/<resto...>` da API REST.
    pub(super) fn segments<'a>(&'a self, rest: &[&'a str]) -> Vec<&'a str> {
        let mut segments = vec!["repos", self.owner.as_str(), self.name.as_str()];
        segments.extend_from_slice(rest);
        segments
    }
}

#[derive(Deserialize)]
struct SearchProjects {
    search: String,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct ListMergeRequests {
    project: Option<String>,
    scope: Option<String>,
    state: Option<String>,
    search: Option<String>,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct MergeRequestRef {
    project: String,
    iid: u64,
}

#[derive(Deserialize)]
struct ListDiscussions {
    project: String,
    iid: u64,
    #[serde(default)]
    only_unresolved: bool,
}

#[derive(Deserialize)]
struct ReplyToDiscussion {
    discussion_id: String,
    iid: u64,
    body: String,
}

#[derive(Deserialize)]
struct ResolveDiscussion {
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
    project: String,
    iid: u64,
    body: String,
}

#[derive(Deserialize)]
struct CreateMergeRequest {
    project: String,
    source_branch: String,
    target_branch: Option<String>,
    title: String,
    description: Option<String>,
    draft: Option<bool>,
    assign_to_me: Option<bool>,
}

#[derive(Deserialize)]
struct UpdateMergeRequest {
    project: String,
    iid: u64,
    title: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct ListPipelines {
    project: String,
    #[serde(rename = "ref")]
    git_ref: Option<String>,
    status: Option<String>,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct GetFile {
    project: String,
    path: String,
    #[serde(rename = "ref")]
    git_ref: Option<String>,
}

/// API do GitHub com o token da integração: REST em `api.github.com` (ou `<servidor>/api/v3`) e GraphQL.
pub(super) struct Api<'a> {
    pub(super) client: &'a Client,
    pub(super) access: &'a IntegrationAccess,
}

impl Api<'_> {
    /// `<api>/<segmentos>`: cada segmento é codificado inteiro (uma branch `feature/x` vira `feature%2Fx`).
    fn url(&self, segments: &[&str]) -> Result<Url, CallError> {
        let invalid = || CallError::Service(tr("Endereço do GitHub inválido.", "Invalid GitHub address.").into());
        let mut url = Url::parse(&github_api_url(&self.access.base_url)).map_err(|_| invalid())?;
        url.path_segments_mut().map_err(|_| invalid())?.pop_if_empty().extend(segments);
        Ok(url)
    }

    fn request(&self, method: Method, url: Url) -> reqwest::RequestBuilder {
        self.client
            .request(method, url)
            .bearer_auth(&self.access.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
    }

    pub(super) async fn send(
        &self,
        method: Method,
        segments: &[&str],
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<reqwest::Response, CallError> {
        let mut request = self.request(method, self.url(segments)?).query(query);
        if let Some(body) = body {
            request = request.json(&body);
        }
        checked(request.send().await).await
    }

    pub(super) async fn get_json(&self, segments: &[&str], query: &[(&str, String)]) -> Result<Value, CallError> {
        let response = self.send(Method::GET, segments, query, None).await?;
        response.json().await.map_err(|e| unexpected(e.to_string()))
    }

    /// Consulta ou mutação GraphQL; os erros dela voltam como falha do serviço.
    pub(super) async fn graphql(&self, query: &str, variables: Value) -> Result<Value, CallError> {
        let url = Url::parse(&github_graphql_url(&self.access.base_url))
            .map_err(|_| CallError::Service(tr("Endereço do GitHub inválido.", "Invalid GitHub address.").into()))?;
        let request = self.request(Method::POST, url).json(&json!({ "query": query, "variables": variables }));
        let response: Value = checked(request.send().await).await?.json().await.map_err(|e| unexpected(e.to_string()))?;
        match response["errors"].as_array().and_then(|errors| errors.first()) {
            Some(error) => Err(CallError::Service(match locale() {
                Locale::PtBr => format!("O GitHub recusou a operação: {}", error["message"].as_str().unwrap_or_default()),
                Locale::En => format!("GitHub refused the operation: {}", error["message"].as_str().unwrap_or_default()),
            })),
            None => Ok(response["data"].clone()),
        }
    }
}

fn unexpected(detail: String) -> CallError {
    CallError::Service(format!("{} {detail}", tr("Resposta inesperada do GitHub:", "Unexpected response from GitHub:")))
}

/// Não repassar respostas brutas ou cabeçalhos de autorização à interface.
async fn denied(response: reqwest::Response) -> CallError {
    let headers = response.headers();
    let retry = headers.get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    let exhausted = headers.get("x-ratelimit-remaining").is_some_and(|v| v == "0");
    let sso = headers.get("x-github-sso").is_some_and(|v| v.as_bytes().starts_with(b"required"));
    let path = response.url().path().to_owned();
    let status = response.status();
    let body = response.json::<Value>().await.unwrap_or_default();
    let message = body["message"].as_str().unwrap_or_default().to_ascii_lowercase();
    let reason = if status == StatusCode::TOO_MANY_REQUESTS || exhausted || retry.is_some()
        || message.contains("rate limit") || message.contains("abuse detection")
    {
        match retry {
            Some(seconds) => match locale() {
                Locale::PtBr => format!("Limite de chamadas do GitHub atingido. Tente novamente em {seconds} s."),
                Locale::En => format!("GitHub API rate limit reached. Retry in {seconds} s."),
            },
            None => tr("Limite de chamadas do GitHub atingido. Aguarde antes de tentar novamente.",
                       "GitHub API rate limit reached. Wait before retrying.").into(),
        }
    } else if sso || message.contains("saml") {
        tr("Autorize o token no SSO da organização no GitHub e tente novamente.",
           "Authorize your token for the organization's GitHub SSO and retry.").into()
    } else if path.ends_with("/user/repos") || (path.contains("/orgs/") && path.ends_with("/repos")) {
        let hint = tr("O GitHub recusou a criação do repositório privado. Confira o proprietário e a permissão de escrita em Repository creation ou Administration no token fine-grained. No clássico, confira o escopo repo.",
                      "GitHub denied private repository creation. Check the resource owner and Repository creation or Administration write permission on your fine-grained token. Classic tokens require the repo scope.");
        if path.contains("/orgs/") {
            format!("{hint} {}", tr("Confira também se a organização permite criar repositórios privados.",
                                    "Also check whether the organization allows private repository creation."))
        } else {
            hint.into()
        }
    } else {
        tr("O GitHub recusou o acesso. Confira se o token tem acesso ao repositório e permissão para esta operação.",
           "GitHub denied access. Check the token's repository access and permissions for this operation.").into()
    };
    CallError::Service(format!("GitHub HTTP {} · {reason}", status.as_u16()))
}

/// Resposta com sucesso, ou a falha traduzida para o agente.
async fn checked(sent: reqwest::Result<reqwest::Response>) -> Result<reqwest::Response, CallError> {
    let response = sent.map_err(|e| {
        CallError::Network(match locale() {
            Locale::PtBr => format!("Não foi possível falar com o GitHub ({e})."),
            Locale::En => format!("Could not reach GitHub ({e})."),
        })
    })?;
    match response.status() {
        status if status.is_success() => Ok(response),
        StatusCode::UNAUTHORIZED => Err(CallError::Service(
            tr(
                "O GitHub recusou o token. Conecte-o de novo em Configurações > Integrações.",
                "GitHub rejected the token. Connect it again in Settings > Integrations.",
            )
            .into(),
        )),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => Err(denied(response).await),
        StatusCode::NOT_FOUND => Err(CallError::Service(
            tr(
                "Não encontrado no GitHub (confira o repositório, o número ou o caminho, e se o token enxerga o repositório).",
                "Not found in GitHub (check the repository, the number or the path, and whether the token can see the repository).",
            )
            .into(),
        )),
        status => {
            let detail = response.text().await.unwrap_or_default();
            if status == StatusCode::UNPROCESSABLE_ENTITY && detail.to_ascii_lowercase().contains("not all refs are readable") {
                return Err(CallError::Service(tr(
                    "GitHub HTTP 422 · Não foi possível ler uma das branches do PR. Confira se ambas existem no remoto e se o token do proprietário tem acesso ao repositório com Contents (leitura) e Pull requests (leitura e escrita).",
                    "GitHub HTTP 422 · Could not read one of the PR branches. Check that both exist on the remote and that the owner's token has repository access with Contents (read) and Pull requests (read and write).",
                ).into()));
            }
            let message = match locale() {
                Locale::PtBr => format!("O GitHub respondeu com erro (HTTP {}): {}", status.as_u16(), truncate(&detail, 300)),
                Locale::En => format!("GitHub responded with an error (HTTP {}): {}", status.as_u16(), truncate(&detail, 300)),
            };
            Err(CallError::Service(message))
        }
    }
}

fn limit(requested: Option<u32>) -> String {
    requested.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT).to_string()
}

fn json_output(value: Value) -> ToolOutput {
    ToolOutput::text(serde_json::to_string_pretty(&value).unwrap_or_default())
}

pub(super) fn as_list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

async fn search_projects(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: SearchProjects = parse(arguments)?;
    let query = [("q", format!("{} in:name fork:true", args.search.trim())), ("sort", "updated".into()), ("per_page", limit(args.limit))];
    let found = api.get_json(&["search", "repositories"], &query).await?;
    Ok(json_output(Value::Array(
        as_list(&found["items"])
            .map(|r| json!({ "id": r["id"], "path": r["full_name"], "defaultBranch": r["default_branch"], "url": r["html_url"] }))
            .collect(),
    )))
}

/// Qualificadores da busca de pull requests: o estado (`merged` é um estado à parte no GitHub) e o escopo.
fn search_qualifiers(state: &str, scope: &str) -> Vec<&'static str> {
    let mut qualifiers = vec!["is:pr"];
    qualifiers.extend(match state {
        "merged" => Some("is:merged"),
        "closed" => Some("is:unmerged is:closed"),
        "all" => None,
        _ => Some("is:open"),
    });
    qualifiers.extend(match scope {
        "created_by_me" => Some("author:@me"),
        "all" => None,
        _ => Some("assignee:@me"),
    });
    qualifiers
}

async fn list_merge_requests(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ListMergeRequests = parse(arguments)?;
    let repository = args.project.as_deref().map(Repository::parse).transpose()?;
    let state = args.state.unwrap_or_else(|| "opened".into());
    let search = args.search.filter(|s| !s.trim().is_empty());
    // A lista do repositório não filtra por texto nem separa os aceitos: nesses casos, a busca.
    if let (Some(repository), None, "opened" | "all") = (&repository, &search, state.as_str()) {
        let github_state = if state == "all" { "all" } else { "open" };
        let query = [
            ("state", github_state.to_string()),
            ("sort", "updated".into()),
            ("direction", "desc".into()),
            ("per_page", limit(args.limit)),
        ];
        let list = api.get_json(&repository.segments(&["pulls"]), &query).await?;
        return Ok(json_output(Value::Array(as_list(&list).map(pull_request_summary).collect())));
    }
    let default_scope = if repository.is_some() { "all" } else { "assigned_to_me" };
    let scope = args.scope.unwrap_or_else(|| default_scope.into());
    // "all" sem repositório seria o GitHub inteiro: fica nos pull requests em que o usuário participa.
    let mut terms: Vec<String> = search_qualifiers(&state, &scope).into_iter().map(str::to_string).collect();
    match &repository {
        Some(repository) => terms.push(format!("repo:{}", repository.full_name())),
        None if scope == "all" => terms.push("involves:@me".into()),
        None => {}
    }
    terms.extend(search);
    let query = [("q", terms.join(" ")), ("sort", "updated".into()), ("order", "desc".into()), ("per_page", limit(args.limit))];
    let found = api.get_json(&["search", "issues"], &query).await?;
    Ok(json_output(Value::Array(as_list(&found["items"]).map(search_item_summary).collect())))
}

async fn pull_request(api: &Api<'_>, repository: &Repository, number: u64) -> Result<Value, CallError> {
    api.get_json(&repository.segments(&["pulls", &number.to_string()]), &[]).await
}

async fn get_merge_request(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: MergeRequestRef = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let pr = pull_request(api, &repository, args.iid).await?;
    let head_sha = pr["head"]["sha"].as_str().unwrap_or_default().to_string();
    let runs = api.get_json(&repository.segments(&["actions", "runs"]), &[("head_sha", head_sha), ("per_page", "1".into())]).await;
    let latest_run = runs.ok().and_then(|runs| runs["workflow_runs"].as_array().and_then(|runs| runs.first().cloned()));
    let mut detail = pull_request_summary(&pr);
    let extra = json!({
        "description": pr["body"],
        "labels": Value::Array(as_list(&pr["labels"]).map(|label| label["name"].clone()).collect()),
        "mergeable": pr["mergeable"],
        "mergeableState": pr["mergeable_state"],
        "hasConflicts": pr["mergeable_state"] == "dirty",
        "pipeline": latest_run.map(|run| json!({
            "id": run["id"], "name": run["name"], "status": run["status"], "conclusion": run["conclusion"], "url": run["html_url"],
        })),
        "createdAt": pr["created_at"],
        "mergedAt": pr["merged_at"],
        "changesCount": pr["changed_files"],
        "comments": pr["comments"].as_u64().unwrap_or(0) + pr["review_comments"].as_u64().unwrap_or(0),
    });
    detail.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    Ok(json_output(detail))
}

async fn get_merge_request_changes(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: MergeRequestRef = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let number = args.iid.to_string();
    let files = api.get_json(&repository.segments(&["pulls", &number, "files"]), &[("per_page", MAX_LIMIT.to_string())]).await?;
    let mut text = String::new();
    for file in as_list(&files) {
        let new_path = file["filename"].as_str().unwrap_or_default();
        let header = match file["previous_filename"].as_str() {
            Some(old_path) => format!("{old_path} → {new_path}"),
            None => new_path.to_string(),
        };
        let kind = match file["status"].as_str() {
            Some("added") => tr("novo", "new"),
            Some("removed") => tr("apagado", "deleted"),
            Some("renamed") => tr("renomeado", "renamed"),
            _ => tr("alterado", "modified"),
        };
        let no_diff = || tr("(sem diff: arquivo binário ou grande demais)", "(no diff: binary or too large)");
        let patch = file["patch"].as_str().unwrap_or_else(no_diff);
        text.push_str(&format!("### {header} ({kind})\n{patch}\n"));
    }
    if text.is_empty() {
        text = tr("Sem alterações.", "No changes.").into();
    }
    Ok(ToolOutput::text(truncate(&text, MAX_TEXT_CHARS)))
}

async fn list_merge_request_notes(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: MergeRequestRef = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let number = args.iid.to_string();
    let query = [("per_page", MAX_LIMIT.to_string())];
    let comments_path = repository.segments(&["issues", &number, "comments"]);
    let reviews_path = repository.segments(&["pulls", &number, "reviews"]);
    let (comments, reviews) = tokio::join!(api.get_json(&comments_path, &query), api.get_json(&reviews_path, &query));
    let mut notes: Vec<Value> = as_list(&comments?)
        .map(|c| json!({ "author": c["user"]["login"], "body": c["body"], "createdAt": c["created_at"] }))
        .collect();
    notes.extend(as_list(&reviews?).filter(|r| r["body"].as_str().is_some_and(|body| !body.trim().is_empty())).map(|r| {
        json!({ "author": r["user"]["login"], "body": r["body"], "createdAt": r["submitted_at"], "review": r["state"] })
    }));
    notes.sort_by(|a, b| a["createdAt"].as_str().cmp(&b["createdAt"].as_str()));
    Ok(json_output(Value::Array(notes)))
}

async fn add_merge_request_note(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: AddNote = parse(arguments)?;
    if args.body.trim().is_empty() {
        return Err(CallError::Service(tr("O comentário está vazio.", "The comment is empty.").into()));
    }
    let repository = Repository::parse(&args.project)?;
    let number = args.iid.to_string();
    let comments = repository.segments(&["issues", &number, "comments"]);
    let response = api.send(Method::POST, &comments, &[], Some(json!({ "body": args.body }))).await?;
    let comment: Value = response.json().await.unwrap_or_default();
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Comentário publicado no pull request #{number}: {}", comment["html_url"].as_str().unwrap_or_default()),
        Locale::En => format!("Comment posted on pull request #{number}: {}", comment["html_url"].as_str().unwrap_or_default()),
    }))
}

/// Threads de revisão de um pull request (nós do GraphQL).
pub(super) async fn review_threads(api: &Api<'_>, repository: &Repository, number: u64) -> Result<Vec<Value>, CallError> {
    let variables = json!({ "owner": repository.owner, "name": repository.name, "number": number });
    let data = api.graphql(REVIEW_THREADS_QUERY, variables).await?;
    Ok(as_list(&data["repository"]["pullRequest"]["reviewThreads"]["nodes"]).cloned().collect())
}

async fn list_merge_request_discussions(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ListDiscussions = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let threads: Vec<Value> = review_threads(api, &repository, args.iid)
        .await?
        .iter()
        .map(thread_summary)
        .filter(|thread| !args.only_unresolved || thread["resolved"] != true)
        .collect();
    Ok(json_output(Value::Array(threads)))
}

/// Uma thread como o agente precisa: id, situação, onde está no código e as respostas (o mesmo formato do GitLab).
fn thread_summary(thread: &Value) -> Value {
    let comments = as_list(&thread["comments"]["nodes"])
        .map(|c| json!({ "author": c["author"]["login"], "body": c["body"], "createdAt": c["createdAt"] }))
        .collect::<Vec<_>>();
    json!({
        "id": thread["id"],
        "resolvable": true,
        "resolved": thread["isResolved"] == true,
        "file": thread["path"],
        "line": thread["line"].as_u64().or_else(|| thread["originalLine"].as_u64()),
        "notes": comments,
    })
}

async fn reply_to_merge_request_discussion(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ReplyToDiscussion = parse(arguments)?;
    if args.body.trim().is_empty() {
        return Err(CallError::Service(tr("A resposta está vazia.", "The reply is empty.").into()));
    }
    let thread = args.discussion_id.trim();
    let mutation = "mutation($thread: ID!, $body: String!) { addPullRequestReviewThreadReply(input: { pullRequestReviewThreadId: $thread, \
                    body: $body }) { comment { url } } }";
    api.graphql(mutation, json!({ "thread": thread, "body": args.body })).await?;
    let number = args.iid;
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Resposta publicada na thread {thread} do pull request #{number}."),
        Locale::En => format!("Reply posted on thread {thread} of pull request #{number}."),
    }))
}

async fn resolve_merge_request_discussion(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ResolveDiscussion = parse(arguments)?;
    let thread = args.discussion_id.trim();
    let mutation = if args.resolved {
        "mutation($thread: ID!) { resolveReviewThread(input: { threadId: $thread }) { thread { isResolved } } }"
    } else {
        "mutation($thread: ID!) { unresolveReviewThread(input: { threadId: $thread }) { thread { isResolved } } }"
    };
    api.graphql(mutation, json!({ "thread": thread })).await?;
    let number = args.iid;
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Thread {thread} do pull request #{number} {}.", if args.resolved { "resolvida" } else { "reaberta" }),
        Locale::En => format!("Thread {thread} of pull request #{number} {}.", if args.resolved { "resolved" } else { "reopened" }),
    }))
}

async fn create_merge_request(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: CreateMergeRequest = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let source = args.source_branch.trim().to_string();
    if source.is_empty() || args.title.trim().is_empty() {
        return Err(CallError::Service(tr("Informe a branch de origem e o título.", "Provide the source branch and the title.").into()));
    }
    // Um pull request por branch: repetir a entrega não abre outro.
    let query = [("head", format!("{}:{source}", repository.owner)), ("state", "open".to_string())];
    let existing = api.get_json(&repository.segments(&["pulls"]), &query).await?;
    if let Some(pr) = as_list(&existing).next() {
        let (number, url) = (&pr["number"], pr["html_url"].as_str().unwrap_or_default());
        return Ok(ToolOutput::text(match locale() {
            Locale::PtBr => {
                format!("A branch {source} já tem o pull request #{number} aberto ({url}): nenhum pull request novo foi criado.")
            }
            Locale::En => format!("The branch {source} already has pull request #{number} open ({url}): no new pull request was created."),
        }));
    }
    let target = match args.target_branch.filter(|t| !t.trim().is_empty()) {
        Some(target) => target.trim().to_string(),
        None => default_branch(api, &repository).await?,
    };
    let draft = args.draft.unwrap_or(true);
    let description = args.description.unwrap_or_default();
    let body = json!({ "head": source, "base": target, "title": args.title.trim(), "body": description, "draft": draft });
    let pulls = repository.segments(&["pulls"]);
    // Repositório privado em plano sem rascunho: o GitHub recusa o draft (422); abre sem ele e avisa.
    let (response, draft_refused) = match api.send(Method::POST, &pulls, &[], Some(body.clone())).await {
        Err(CallError::Service(message)) if draft && message.contains("422") && message.to_lowercase().contains("draft") => {
            let mut without_draft = body;
            without_draft["draft"] = Value::Bool(false);
            (api.send(Method::POST, &pulls, &[], Some(without_draft)).await?, true)
        }
        result => (result?, false),
    };
    let pr: Value = response.json().await.unwrap_or_default();
    let (number, url) = (pr["number"].as_u64().unwrap_or_default(), pr["html_url"].as_str().unwrap_or_default().to_string());
    if args.assign_to_me.unwrap_or(true) {
        let me = api.get_json(&["user"], &[]).await?;
        let assignees = json!({ "assignees": [me["login"]] });
        api.send(Method::POST, &repository.segments(&["issues", &number.to_string(), "assignees"]), &[], Some(assignees)).await?;
    }
    let note = if draft_refused {
        tr(
            " (o repositório não aceita rascunho, então foi aberto pronto para revisão)",
            " (the repository does not accept drafts, so it was opened ready for review)",
        )
    } else {
        ""
    };
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Pull request #{number} aberto{note}: {url}"),
        Locale::En => format!("Pull request #{number} opened{note}: {url}"),
    }))
}

/// Branch padrão do repositório (destino de um pull request ou referência de um arquivo quando o agente não diz).
async fn default_branch(api: &Api<'_>, repository: &Repository) -> Result<String, CallError> {
    let info = api.get_json(&repository.segments(&[]), &[]).await?;
    let missing = || CallError::Service(tr("O repositório não tem branch padrão.", "The repository has no default branch.").into());
    info["default_branch"].as_str().map(str::to_string).ok_or_else(missing)
}

async fn update_merge_request(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: UpdateMergeRequest = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let mut body = serde_json::Map::new();
    if let Some(title) = args.title.filter(|t| !t.trim().is_empty()) {
        body.insert("title".into(), Value::String(title.trim().to_string()));
    }
    if let Some(description) = args.description {
        body.insert("body".into(), Value::String(description));
    }
    if body.is_empty() {
        let nothing_to_change = tr("Informe o título ou a descrição a alterar.", "Provide the title or the description to change.");
        return Err(CallError::Service(nothing_to_change.into()));
    }
    let number = args.iid.to_string();
    let response = api.send(Method::PATCH, &repository.segments(&["pulls", &number]), &[], Some(Value::Object(body))).await?;
    let pr: Value = response.json().await.unwrap_or_default();
    let url = pr["html_url"].as_str().unwrap_or_default();
    Ok(ToolOutput::text(match locale() {
        Locale::PtBr => format!("Pull request #{number} alterado: {url}"),
        Locale::En => format!("Pull request #{number} updated: {url}"),
    }))
}

async fn list_pipelines(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: ListPipelines = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let mut query = vec![("per_page", limit(args.limit))];
    query.extend(args.git_ref.map(|r| ("branch", r)));
    query.extend(args.status.map(|s| ("status", s)));
    let runs = api.get_json(&repository.segments(&["actions", "runs"]), &query).await?;
    Ok(json_output(Value::Array(
        as_list(&runs["workflow_runs"])
            .map(|run| {
                json!({
                    "id": run["id"], "name": run["name"], "status": run["status"], "conclusion": run["conclusion"],
                    "ref": run["head_branch"], "sha": run["head_sha"].as_str().map(|s| &s[..s.len().min(8)]),
                    "event": run["event"], "url": run["html_url"], "createdAt": run["created_at"],
                })
            })
            .collect(),
    )))
}

async fn get_file(api: &Api<'_>, arguments: Value) -> Result<ToolOutput, CallError> {
    let args: GetFile = parse(arguments)?;
    let repository = Repository::parse(&args.project)?;
    let git_ref = match args.git_ref.filter(|r| !r.trim().is_empty()) {
        Some(git_ref) => git_ref,
        None => default_branch(api, &repository).await?,
    };
    // Cada parte do caminho é um segmento: o GitHub não aceita a barra codificada no caminho do arquivo.
    let mut segments = repository.segments(&["contents"]);
    segments.extend(args.path.trim().trim_matches('/').split('/'));
    let url = api.url(&segments)?;
    let request = api.request(Method::GET, url).query(&[("ref", git_ref)]).header("Accept", "application/vnd.github.raw");
    let content = checked(request.send().await)
        .await?
        .text()
        .await
        .map_err(|e| {
            CallError::Network(format!("{} {e}", tr("Falha ao ler o arquivo do GitHub:", "Failed to read the file from GitHub:")))
        })?;
    Ok(ToolOutput::text(truncate(&content, MAX_TEXT_CHARS)))
}

fn logins(list: &Value) -> Value {
    Value::Array(as_list(list).map(|user| user["login"].clone()).collect())
}

/// Estado no vocabulário do Orquestra (o do GitLab): aberto, aceito ou fechado sem aceite.
pub(super) fn merge_request_state(pr: &Value) -> &'static str {
    match (pr["state"].as_str(), pr["merged_at"].is_string() || pr["pull_request"]["merged_at"].is_string()) {
        (Some("open"), _) => "opened",
        (_, true) => "merged",
        _ => "closed",
    }
}

fn pull_request_summary(pr: &Value) -> Value {
    json!({
        "reference": format!("{}#{}", pr["base"]["repo"]["full_name"].as_str().unwrap_or_default(), pr["number"]),
        "iid": pr["number"],
        "title": pr["title"],
        "state": merge_request_state(pr),
        "draft": pr["draft"],
        "author": pr["user"]["login"],
        "assignees": logins(&pr["assignees"]),
        "reviewers": logins(&pr["requested_reviewers"]),
        "sourceBranch": pr["head"]["ref"],
        "targetBranch": pr["base"]["ref"],
        "url": pr["html_url"],
        "updatedAt": pr["updated_at"],
    })
}

/// Item da busca: não traz as branches (para elas, get_merge_request).
fn search_item_summary(item: &Value) -> Value {
    let repository = item["repository_url"].as_str().and_then(|url| url.split("/repos/").nth(1)).unwrap_or_default();
    json!({
        "reference": format!("{repository}#{}", item["number"]),
        "project": repository,
        "iid": item["number"],
        "title": item["title"],
        "state": merge_request_state(item),
        "draft": item["draft"],
        "author": item["user"]["login"],
        "assignees": logins(&item["assignees"]),
        "url": item["html_url"],
        "updatedAt": item["updated_at"],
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

    #[tokio::test]
    async fn project_access_errors_distinguish_limits_sso_and_creation_permissions() {
        use reqwest::ResponseBuilderExt;
        for (path, status, header, value, message, expected) in [
            ("user/repos", 403, "x-ratelimit-remaining", "0", "", "limite"),
            ("user/repos", 429, "retry-after", "42", "", "42 s"),
            ("user/repos", 403, "x-ratelimit-remaining", "5", "secondary rate limit", "limite"),
            ("orgs/team/repos", 403, "x-github-sso", "required; url=secret", "", "sso"),
            ("user/repos", 403, "x-ratelimit-remaining", "4", "", "repository creation"),
            ("orgs/team/repos", 403, "x-ratelimit-remaining", "4", "", "organiza"),
            ("repos/team/demo", 403, "x-ratelimit-remaining", "4", "", "acesso"),
            ("repos/team/demo/pulls", 422, "x-ratelimit-remaining", "4", "not all refs are readable", "contents"),
        ] {
            let url = Url::parse(&format!("https://api.github.com/{path}")).unwrap();
            let response = hyper::Response::builder().status(status).url(url).header(header, value)
                .body(json!({"message": message, "detail": "secret"}).to_string()).unwrap();
            let Err(CallError::Service(detail)) = checked(Ok(response.into())).await else { panic!("esperava recusa") };
            assert!(detail.to_lowercase().contains(expected), "{detail}");
            assert!(!detail.contains("secret"));
        }
    }

    fn connection(base_url: &str) -> (Client, IntegrationAccess) {
        (Client::new(), IntegrationAccess { base_url: base_url.into(), token: "t".into() })
    }

    #[test]
    fn urls_go_to_api_github_com_or_under_the_enterprise_server() {
        let (client, access) = connection("https://github.com");
        let api = Api { client: &client, access: &access };
        let repository = Repository::parse("ana/app").ok().unwrap();
        let url = api.url(&repository.segments(&["compare", "main...feature/x"])).ok().unwrap();
        assert_eq!(url.as_str(), "https://api.github.com/repos/ana/app/compare/main...feature%2Fx");

        let (client, access) = connection("https://git.empresa.com.br");
        let api = Api { client: &client, access: &access };
        assert_eq!(api.url(&["user"]).ok().unwrap().as_str(), "https://git.empresa.com.br/api/v3/user");
    }

    #[test]
    fn repositories_come_as_owner_and_name() {
        let repository = Repository::parse(" /ana/app.git/ ").ok().unwrap();
        assert_eq!((repository.owner.as_str(), repository.name.as_str()), ("ana", "app"));
        for invalid in ["app", "ana/", "/app", "ana/app/x"] {
            assert!(Repository::parse(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn the_same_tools_as_gitlab_and_only_publishing_ones_write() {
        let writes: Vec<String> = definitions().into_iter().filter(|d| d.access == ToolAccess::Write).map(|d| d.name).collect();
        let expected = [
            "create_repository",
            REPLY_TO_MERGE_REQUEST_DISCUSSION,
            RESOLVE_MERGE_REQUEST_DISCUSSION,
            ADD_MERGE_REQUEST_NOTE,
            CREATE_MERGE_REQUEST,
            UPDATE_MERGE_REQUEST,
        ];
        assert_eq!(writes, expected);
        assert_eq!(definitions().len(), 14);
        assert!(definitions().iter().all(|d| d.input_schema["type"] == "object"));
    }

    #[test]
    fn pull_requests_use_the_orquestra_states() {
        assert_eq!(merge_request_state(&json!({ "state": "open", "merged_at": null })), "opened");
        assert_eq!(merge_request_state(&json!({ "state": "closed", "merged_at": "2026-12-01T10:00:00Z" })), "merged");
        assert_eq!(merge_request_state(&json!({ "state": "closed", "merged_at": null })), "closed");
        let search_item = json!({ "state": "closed", "pull_request": { "merged_at": "2026-12-01" } });
        assert_eq!(merge_request_state(&search_item), "merged", "item da busca");
    }

    #[test]
    fn the_search_scopes_and_states_become_qualifiers() {
        assert_eq!(search_qualifiers("opened", "assigned_to_me"), ["is:pr", "is:open", "assignee:@me"]);
        assert_eq!(search_qualifiers("merged", "created_by_me"), ["is:pr", "is:merged", "author:@me"]);
        assert_eq!(search_qualifiers("all", "all"), ["is:pr"]);
    }

    #[test]
    fn threads_keep_the_place_in_the_code() {
        let thread = json!({ "id": "PRRT_1", "isResolved": false, "path": "src/a.ts", "line": null, "originalLine": 12,
            "comments": { "nodes": [{ "author": { "login": "ana" }, "body": "Faltou o teste", "createdAt": "2026-12-01" }] } });
        let summary = thread_summary(&thread);
        let place = (summary["id"].as_str(), summary["file"].as_str(), summary["line"].as_u64());
        assert_eq!(place, (Some("PRRT_1"), Some("src/a.ts"), Some(12)));
        assert_eq!((summary["resolvable"].as_bool(), summary["resolved"].as_bool()), (Some(true), Some(false)));
        assert_eq!(summary["notes"][0]["author"], "ana");
    }
}
