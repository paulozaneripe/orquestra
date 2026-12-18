//! Aba MRs pela API REST v4 do GitLab: os MRs que saem de uma branch, com as threads abertas, as últimas pipelines (com
//! os jobs) e o snapshot. Cada MR é montado em paralelo; dentro dele, as consultas também.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, Method};
use serde_json::{json, Value};
use tokio::task::JoinSet;

use super::gitlab::{as_list, Api, CallError};
use super::http_client;
use crate::application::ports::{IntegrationAccess, MergeRequestTracker};
use crate::domain::locale::tr;
use crate::domain::merge_request::{
    draft_title, snapshot_version, snapshot_version_in_log, JobAction, MergeRequestOverview, PipelineJob, PipelineSignal, PipelineSummary,
    SnapshotBuild, ThreadCounts, ThreadSeverity, SNAPSHOT_ARTIFACT,
};
use crate::domain::setup::IntegrationKind;

const TIMEOUT: Duration = Duration::from_secs(30);
/// MRs por branch: a aba mostra os da tarefa, que são poucos.
const MERGE_REQUESTS_PER_BRANCH: &str = "5";
/// Pipelines por MR na aba.
const PIPELINES_PER_MERGE_REQUEST: &str = "3";

/// Versão do snapshot por (projeto, job): a de um job que passou não muda, e o log é grande para ler a cada atualização.
#[derive(Clone, Default)]
struct VersionCache(Arc<Mutex<HashMap<(String, u64), String>>>);

impl VersionCache {
    fn get(&self, project: &str, job_id: u64) -> Option<String> {
        self.0.lock().ok()?.get(&(project.to_string(), job_id)).cloned()
    }

    fn remember(&self, project: &str, job_id: u64, version: &str) {
        if let Ok(mut versions) = self.0.lock() {
            versions.insert((project.to_string(), job_id), version.to_string());
        }
    }
}

pub struct GitlabMergeRequestTracker {
    client: Client,
    versions: VersionCache,
}

impl GitlabMergeRequestTracker {
    pub fn new() -> Self {
        Self { client: http_client(TIMEOUT), versions: VersionCache::default() }
    }
}

fn message(error: CallError) -> String {
    match error {
        CallError::Service(message) | CallError::Network(message) => message,
    }
}

#[async_trait]
impl MergeRequestTracker for GitlabMergeRequestTracker {
    fn kind(&self) -> IntegrationKind {
        IntegrationKind::Gitlab
    }

    async fn merge_requests(&self, access: &IntegrationAccess, project: &str, source_branch: &str) -> Result<Vec<MergeRequestOverview>, String> {
        let api = Api { client: &self.client, access };
        let query = [
            ("source_branch", source_branch.to_string()),
            ("state", "all".into()),
            ("order_by", "updated_at".into()),
            ("per_page", MERGE_REQUESTS_PER_BRANCH.into()),
        ];
        let list = api.get_json(&["projects", project, "merge_requests"], &query).await.map_err(message)?;
        // MR fechado sem merge não é da entrega (foi descartado).
        let found: Vec<Value> = as_list(&list).filter(|mr| mr["state"] != "closed").cloned().collect();
        let mut tasks = JoinSet::new();
        for (index, mr) in found.into_iter().enumerate() {
            let (client, access, project, versions) = (self.client.clone(), access.clone(), project.to_string(), self.versions.clone());
            tasks.spawn(async move { (index, overview(&Api { client: &client, access: &access }, &project, &mr, &versions).await) });
        }
        let mut overviews = Vec::new();
        while let Some(joined) = tasks.join_next().await {
            let (index, overview) = joined.map_err(|e| format!("{} {e}", tr("Consulta ao GitLab interrompida:", "GitLab query interrupted:")))?;
            overviews.push((index, overview.map_err(message)?));
        }
        overviews.sort_by_key(|(index, _)| *index);
        Ok(overviews.into_iter().map(|(_, overview)| overview).collect())
    }

    async fn run_job(&self, access: &IntegrationAccess, project: &str, job_id: u64, action: JobAction) -> Result<(), String> {
        let api = Api { client: &self.client, access };
        let endpoint = match action {
            JobAction::Play => "play",
            JobAction::Retry => "retry",
            JobAction::Cancel => "cancel",
        };
        api.send(Method::POST, &["projects", project, "jobs", &job_id.to_string(), endpoint], &[], None).await.map(|_| ()).map_err(message)
    }

    async fn start_pipeline(&self, access: &IntegrationAccess, project: &str, branch: &str) -> Result<(), String> {
        let api = Api { client: &self.client, access };
        api.send(Method::POST, &["projects", project, "pipeline"], &[("ref", branch.to_string())], None).await.map(|_| ()).map_err(message)
    }

    /// O GitLab 14 marca o rascunho pelo prefixo do título.
    async fn set_draft(&self, access: &IntegrationAccess, project: &str, iid: u64, title: &str, draft: bool) -> Result<(), String> {
        let title = draft_title(title, draft);
        update_merge_request(&Api { client: &self.client, access }, project, iid, json!({ "title": title })).await
    }

    async fn close(&self, access: &IntegrationAccess, project: &str, iid: u64) -> Result<(), String> {
        update_merge_request(&Api { client: &self.client, access }, project, iid, json!({ "state_event": "close" })).await
    }
}

async fn update_merge_request(api: &Api<'_>, project: &str, iid: u64, changes: Value) -> Result<(), String> {
    api.send(Method::PUT, &["projects", project, "merge_requests", &iid.to_string()], &[], Some(changes)).await.map(|_| ()).map_err(message)
}

/// Um MR com as threads, as pipelines e o snapshot.
async fn overview(api: &Api<'_>, project: &str, mr: &Value, versions: &VersionCache) -> Result<MergeRequestOverview, CallError> {
    let iid = mr["iid"].as_u64().unwrap_or_default().to_string();
    let discussions_path = ["projects", project, "merge_requests", iid.as_str(), "discussions"];
    let pipelines_path = ["projects", project, "merge_requests", iid.as_str(), "pipelines"];
    let (discussions_query, pipelines_query) = ([("per_page", "100".to_string())], [("per_page", PIPELINES_PER_MERGE_REQUEST.to_string())]);
    let (discussions, pipelines, behind_target_commits) = tokio::join!(
        api.get_json(&discussions_path, &discussions_query),
        api.get_json(&pipelines_path, &pipelines_query),
        behind_target_commits(api, project, mr)
    );
    let threads = open_threads(&discussions?);
    let mut summaries = Vec::new();
    for pipeline in as_list(&pipelines?).take(PIPELINES_PER_MERGE_REQUEST.parse().unwrap_or(3)) {
        summaries.push(pipeline_summary(api, project, pipeline).await?);
    }
    let snapshot = snapshot(api, project, &summaries, versions).await;
    let title = mr["title"].as_str().unwrap_or_default();
    let mut overview = MergeRequestOverview {
        project: project.to_string(),
        code_host: IntegrationKind::Gitlab,
        iid: mr["iid"].as_u64().unwrap_or_default(),
        title: title.to_string(),
        url: mr["web_url"].as_str().unwrap_or_default().to_string(),
        state: mr["state"].as_str().unwrap_or_default().to_string(),
        // GitLab 14 ainda responde `work_in_progress`; os mais novos, `draft`.
        draft: mr["draft"].as_bool().or(mr["work_in_progress"].as_bool()).unwrap_or(false),
        source_branch: mr["source_branch"].as_str().unwrap_or_default().to_string(),
        target_branch: mr["target_branch"].as_str().unwrap_or_default().to_string(),
        threads,
        can_start_pipeline: false,
        pipeline_signal: PipelineSignal::of(&summaries),
        pipelines: summaries,
        snapshot,
        behind_target_commits,
    };
    overview.enable_job_actions();
    Ok(overview)
}

/// Só no MR aberto: quantos commits da branch alvo faltam na da tarefa (`diverged_commits_count`, que a lista de MRs não
/// traz). Sem a resposta, o cartão só não mostra o atraso: o resto do MR continua.
async fn behind_target_commits(api: &Api<'_>, project: &str, mr: &Value) -> Option<u32> {
    if mr["state"] != "opened" {
        return None;
    }
    let iid = mr["iid"].as_u64()?.to_string();
    let query = [("include_diverged_commits_count", "true".to_string())];
    let detail = api.get_json(&["projects", project, "merge_requests", iid.as_str()], &query).await.ok()?;
    diverged_commits(&detail)
}

fn diverged_commits(detail: &Value) -> Option<u32> {
    detail["diverged_commits_count"].as_u64().and_then(|count| u32::try_from(count).ok())
}

/// Threads que pedem resposta: alguma nota resolvível ainda não resolvida. O tipo vem do primeiro comentário.
fn open_threads(discussions: &Value) -> ThreadCounts {
    let mut counts = ThreadCounts::default();
    for discussion in as_list(discussions) {
        let notes: Vec<&Value> = as_list(&discussion["notes"]).collect();
        let is_open = notes.iter().any(|note| note["resolvable"] == true && note["resolved"] != true);
        if let (true, Some(first)) = (is_open, notes.first()) {
            counts.add(ThreadSeverity::of_comment(first["body"].as_str().unwrap_or_default()));
        }
    }
    counts
}

async fn pipeline_summary(api: &Api<'_>, project: &str, pipeline: &Value) -> Result<PipelineSummary, CallError> {
    let id = pipeline["id"].as_u64().unwrap_or_default();
    let jobs = api.get_json(&["projects", project, "pipelines", &id.to_string(), "jobs"], &[("per_page", "100".into())]).await?;
    // A API lista os jobs do mais novo para o mais antigo; na tela, na ordem dos estágios.
    let mut jobs: Vec<PipelineJob> = as_list(&jobs)
        .map(|job| {
            let text = |field: &str| job[field].as_str().unwrap_or_default().to_string();
            PipelineJob::new(job["id"].as_u64().unwrap_or_default(), text("name"), text("stage"), text("status"))
                .allowing_failure(job["allow_failure"].as_bool().unwrap_or(false))
        })
        .collect();
    jobs.reverse();
    let text = |field: &str| pipeline[field].as_str().unwrap_or_default().to_string();
    Ok(PipelineSummary::new(id, text("status"), pipeline["source"].as_str().map(str::to_string), text("web_url"), text("created_at"), jobs))
}

/// Estado do snapshot mais recente e a última versão publicada (lida do artefato do último snapshot que passou).
async fn snapshot(api: &Api<'_>, project: &str, pipelines: &[PipelineSummary], versions: &VersionCache) -> Option<SnapshotBuild> {
    let (latest_pipeline, latest_job) = pipelines.iter().find_map(|p| Some((p, p.snapshot_job()?)))?;
    let succeeded = pipelines.iter().find_map(|p| p.snapshot_job().filter(|job| job.status == "success"));
    let version = match succeeded {
        Some(job) => match versions.get(project, job.id) {
            Some(version) => Some(version),
            None => {
                let version = published_version(api, project, job.id).await;
                if let Some(version) = &version {
                    versions.remember(project, job.id, version);
                }
                version
            }
        },
        None => None,
    };
    Some(SnapshotBuild { pipeline_id: latest_pipeline.id, job_id: latest_job.id, status: latest_job.status.clone(), version })
}

/// Versão de um snapshot que passou: do artefato `snapshot.env` quando ele é baixável; senão, do log do job.
async fn published_version(api: &Api<'_>, project: &str, job_id: u64) -> Option<String> {
    let job = job_id.to_string();
    let artifact = text_of(api, &["projects", project, "jobs", &job, "artifacts", SNAPSHOT_ARTIFACT]).await;
    if let Some(version) = artifact.as_deref().and_then(snapshot_version) {
        return Some(version);
    }
    text_of(api, &["projects", project, "jobs", &job, "trace"]).await.as_deref().and_then(snapshot_version_in_log)
}

/// Corpo de um GET em texto; falha (ex.: 404) vira nada.
async fn text_of(api: &Api<'_>, segments: &[&str]) -> Option<String> {
    api.send(Method::GET, segments, &[], None).await.ok()?.text().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_unresolved_resolvable_threads_count() {
        let discussions = json!([
            { "notes": [{ "resolvable": true, "resolved": false, "body": "⚠️ **Warning — Cobertura**" }] },
            { "notes": [{ "resolvable": true, "resolved": true, "body": "💡 **Suggestion — Já resolvida**" }] },
            { "notes": [{ "resolvable": false, "body": "## Dev IA — Code Review" }] },
            { "notes": [{ "resolvable": true, "resolved": true, "body": "🚫 Blocker" }, { "resolvable": true, "resolved": false, "body": "resposta" }] },
        ]);
        let counts = open_threads(&discussions);
        assert_eq!((counts.warnings, counts.suggestions, counts.blockers, counts.others), (1, 0, 1, 0));
    }

    #[test]
    fn reads_how_many_commits_the_branch_is_behind() {
        assert_eq!(diverged_commits(&json!({ "diverged_commits_count": 3 })), Some(3));
        assert_eq!(diverged_commits(&json!({ "diverged_commits_count": 0 })), Some(0));
        assert_eq!(diverged_commits(&json!({ "diverged_commits_count": null })), None, "GitLab sem o número");
        assert_eq!(diverged_commits(&json!({})), None);
    }
}
