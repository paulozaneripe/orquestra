//! Aba MRs pelo GitHub: os pull requests que saem de uma branch, com as threads de revisão abertas, as últimas execuções do
//! GitHub Actions (com os jobs) e quantos commits a branch está atrás da base. Os estados vêm no vocabulário do Orquestra
//! (o do GitLab), para a tela e as regras serem as mesmas nos dois hosts.
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, Method};
use serde_json::{json, Value};
use tokio::task::JoinSet;

use super::github::{as_list, merge_request_state, review_threads, Api, CallError, Repository};
use super::http_client;
use crate::application::ports::{IntegrationAccess, MergeRequestTracker};
use crate::domain::locale::tr;
use crate::domain::merge_request::{
    JobAction, MergeRequestOverview, PipelineJob, PipelineSignal, PipelineSummary, ThreadCounts, ThreadSeverity,
};
use crate::domain::setup::IntegrationKind;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Pull requests por branch: a aba mostra os da tarefa, que são poucos.
const PULL_REQUESTS_PER_BRANCH: &str = "5";
/// Execuções do Actions por pull request na aba.
const RUNS_PER_PULL_REQUEST: usize = 3;

pub struct GithubMergeRequestTracker {
    client: Client,
}

impl GithubMergeRequestTracker {
    pub fn new() -> Self {
        Self { client: http_client(TIMEOUT) }
    }
}

fn repository(project: &str) -> Result<Repository, String> {
    Repository::parse(project).map_err(CallError::into_message)
}

#[async_trait]
impl MergeRequestTracker for GithubMergeRequestTracker {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::Github
    }

    async fn merge_requests(
        &self,
        access: &IntegrationAccess,
        project: &str,
        source_branch: &str,
    ) -> Result<Vec<MergeRequestOverview>, String> {
        let api = Api { client: &self.client, access };
        let repository = repository(project)?;
        let query = [
            ("head", format!("{}:{source_branch}", repository.owner)),
            ("state", "all".into()),
            ("sort", "updated".into()),
            ("direction", "desc".into()),
            ("per_page", PULL_REQUESTS_PER_BRANCH.into()),
        ];
        let list = api.get_json(&repository.segments(&["pulls"]), &query).await.map_err(CallError::into_message)?;
        // Pull request fechado sem merge não é da entrega (foi descartado).
        let found: Vec<Value> = as_list(&list).filter(|pr| merge_request_state(pr) != "closed").cloned().collect();
        let mut tasks = JoinSet::new();
        for (index, pr) in found.into_iter().enumerate() {
            let (client, access, project) = (self.client.clone(), access.clone(), project.to_string());
            tasks.spawn(async move { (index, overview(&Api { client: &client, access: &access }, &project, &pr).await) });
        }
        let mut overviews = Vec::new();
        while let Some(joined) = tasks.join_next().await {
            let interrupted = |e| format!("{} {e}", tr("Consulta ao GitHub interrompida:", "GitHub query interrupted:"));
            let (index, overview) = joined.map_err(interrupted)?;
            overviews.push((index, overview.map_err(CallError::into_message)?));
        }
        overviews.sort_by_key(|(index, _)| *index);
        Ok(overviews.into_iter().map(|(_, overview)| overview).collect())
    }

    /// No GitHub o job roda de novo sozinho, mas o cancelamento é da execução inteira; job manual não existe.
    async fn run_job(&self, access: &IntegrationAccess, project: &str, job_id: u64, action: JobAction) -> Result<(), String> {
        let api = Api { client: &self.client, access };
        let repository = repository(project)?;
        let job = job_id.to_string();
        let result = match action {
            JobAction::Retry => {
                api.send(Method::POST, &repository.segments(&["actions", "jobs", &job, "rerun"]), &[], None).await.map(|_| ())
            }
            JobAction::Cancel => {
                let detail = api.get_json(&repository.segments(&["actions", "jobs", &job]), &[]).await.map_err(CallError::into_message)?;
                let run = detail["run_id"].as_u64().unwrap_or_default().to_string();
                api.send(Method::POST, &repository.segments(&["actions", "runs", &run, "cancel"]), &[], None).await.map(|_| ())
            }
            JobAction::Play => return Err(tr("O GitHub Actions não tem job manual.", "GitHub Actions has no manual job.").into()),
        };
        result.map_err(CallError::into_message)
    }

    async fn start_pipeline(&self, _: &IntegrationAccess, _: &str, _: &str) -> Result<(), String> {
        Err(tr(
            "No GitHub, as execuções do Actions começam pelos eventos do workflow (push, pull request).",
            "On GitHub, Actions runs start from the workflow events (push, pull request).",
        )
        .into())
    }

    /// O rascunho é um estado do pull request (não o título): pelo GraphQL, com o id do nó.
    async fn set_draft(&self, access: &IntegrationAccess, project: &str, iid: u64, _: &str, draft: bool) -> Result<(), String> {
        let api = Api { client: &self.client, access };
        let repository = repository(project)?;
        let pr = api.get_json(&repository.segments(&["pulls", &iid.to_string()]), &[]).await.map_err(CallError::into_message)?;
        let mutation = if draft {
            "mutation($id: ID!) { convertPullRequestToDraft(input: { pullRequestId: $id }) { pullRequest { isDraft } } }"
        } else {
            "mutation($id: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $id }) { pullRequest { isDraft } } }"
        };
        api.graphql(mutation, json!({ "id": pr["node_id"] })).await.map(|_| ()).map_err(CallError::into_message)
    }

    async fn close(&self, access: &IntegrationAccess, project: &str, iid: u64) -> Result<(), String> {
        let api = Api { client: &self.client, access };
        let repository = repository(project)?;
        let number = iid.to_string();
        let segments = repository.segments(&["pulls", &number]);
        api.send(Method::PATCH, &segments, &[], Some(json!({ "state": "closed" }))).await.map(|_| ()).map_err(CallError::into_message)
    }
}

/// Um pull request com as threads, as execuções do Actions e o atraso em relação à base.
async fn overview(api: &Api<'_>, project: &str, pr: &Value) -> Result<MergeRequestOverview, CallError> {
    let repository = Repository::parse(project)?;
    let number = pr["number"].as_u64().unwrap_or_default();
    let branch = pr["head"]["ref"].as_str().unwrap_or_default().to_string();
    let runs_query = [("branch", branch.clone()), ("per_page", RUNS_PER_PULL_REQUEST.to_string())];
    let runs_path = repository.segments(&["actions", "runs"]);
    let (threads, runs, behind_target_commits) = tokio::join!(
        review_threads(api, &repository, number),
        api.get_json(&runs_path, &runs_query),
        behind_target_commits(api, &repository, pr)
    );
    let mut pipelines = Vec::new();
    for run in as_list(&runs?["workflow_runs"]).take(RUNS_PER_PULL_REQUEST) {
        pipelines.push(run_summary(api, &repository, run).await?);
    }
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut overview = MergeRequestOverview {
        project: project.to_string(),
        code_host: IntegrationKind::Github,
        iid: number,
        title: text(&pr["title"]),
        url: text(&pr["html_url"]),
        state: merge_request_state(pr).to_string(),
        draft: pr["draft"].as_bool().unwrap_or(false),
        source_branch: branch,
        target_branch: text(&pr["base"]["ref"]),
        threads: open_threads(&threads?),
        can_start_pipeline: false,
        pipeline_signal: PipelineSignal::of(&pipelines),
        pipelines,
        snapshot: None,
        behind_target_commits,
    };
    overview.enable_job_actions();
    // Sem workflow_dispatch configurado, não há como iniciar uma execução pela aba.
    overview.can_start_pipeline = false;
    Ok(overview)
}

/// Só no pull request aberto: quantos commits da base faltam na branch da tarefa. Sem a resposta, o cartão só não mostra o
/// atraso.
async fn behind_target_commits(api: &Api<'_>, repository: &Repository, pr: &Value) -> Option<u32> {
    if merge_request_state(pr) != "opened" {
        return None;
    }
    let (base, head) = (pr["base"]["ref"].as_str()?, pr["head"]["sha"].as_str()?);
    let compare = format!("{base}...{head}");
    let comparison = api.get_json(&repository.segments(&["compare", &compare]), &[("per_page", "1".to_string())]).await.ok()?;
    comparison["behind_by"].as_u64().and_then(|count| u32::try_from(count).ok())
}

/// Threads de revisão ainda não resolvidas, pelo tipo do primeiro comentário.
fn open_threads(threads: &[Value]) -> ThreadCounts {
    let mut counts = ThreadCounts::default();
    for thread in threads.iter().filter(|thread| thread["isResolved"] != true) {
        let first = thread["comments"]["nodes"][0]["body"].as_str().unwrap_or_default();
        counts.add(ThreadSeverity::of_comment(first));
    }
    counts
}

/// Situação do Actions (`status` + `conclusion`) no vocabulário das pipelines do Orquestra.
fn pipeline_status(status: Option<&str>, conclusion: Option<&str>) -> &'static str {
    match (status, conclusion) {
        (Some("completed"), Some("success")) => "success",
        (Some("completed"), Some("cancelled")) => "canceled",
        (Some("completed"), Some("skipped" | "neutral")) => "skipped",
        (Some("completed"), _) => "failed",
        (Some("in_progress"), _) => "running",
        _ => "pending",
    }
}

async fn run_summary(api: &Api<'_>, repository: &Repository, run: &Value) -> Result<PipelineSummary, CallError> {
    let id = run["id"].as_u64().unwrap_or_default();
    let stage = run["name"].as_str().unwrap_or_default().to_string();
    let jobs = api.get_json(&repository.segments(&["actions", "runs", &id.to_string(), "jobs"]), &[("per_page", "100".into())]).await?;
    let jobs: Vec<PipelineJob> = as_list(&jobs["jobs"])
        .map(|job| {
            let status = pipeline_status(job["status"].as_str(), job["conclusion"].as_str());
            let name = job["name"].as_str().unwrap_or_default().to_string();
            PipelineJob::new(job["id"].as_u64().unwrap_or_default(), name, stage.clone(), status.to_string())
        })
        .collect();
    let status = pipeline_status(run["status"].as_str(), run["conclusion"].as_str()).to_string();
    let text = |field: &str| run[field].as_str().unwrap_or_default().to_string();
    Ok(PipelineSummary::new(id, status, run["event"].as_str().map(str::to_string), text("html_url"), text("created_at"), jobs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_statuses_become_pipeline_statuses() {
        assert_eq!(pipeline_status(Some("completed"), Some("success")), "success");
        assert_eq!(pipeline_status(Some("completed"), Some("failure")), "failed");
        assert_eq!(pipeline_status(Some("completed"), Some("timed_out")), "failed");
        assert_eq!(pipeline_status(Some("completed"), Some("cancelled")), "canceled");
        assert_eq!(pipeline_status(Some("completed"), Some("skipped")), "skipped");
        assert_eq!(pipeline_status(Some("in_progress"), None), "running");
        assert_eq!(pipeline_status(Some("queued"), None), "pending");
        assert_eq!(pipeline_status(Some("waiting"), None), "pending");
        assert_eq!(JobAction::for_status(pipeline_status(Some("completed"), Some("failure"))), Some(JobAction::Retry));
        assert_eq!(JobAction::for_status(pipeline_status(Some("in_progress"), None)), Some(JobAction::Cancel));
    }

    #[test]
    fn only_unresolved_threads_count() {
        let thread = |resolved: bool, body: &str| json!({ "isResolved": resolved, "comments": { "nodes": [{ "body": body }] } });
        let threads = [thread(false, "⚠️ **Warning — Cobertura**"), thread(true, "🚫 Blocker"), thread(false, "Poderia renomear?")];
        let counts = open_threads(&threads);
        assert_eq!((counts.warnings, counts.blockers, counts.others), (1, 0, 1));
    }
}
