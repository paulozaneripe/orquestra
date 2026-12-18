//! Merge requests da conversa, como a aba MRs mostra: as threads abertas por tipo, as últimas pipelines e o snapshot.
//! As regras daqui não dependem do GitLab: o adaptador traz os dados, o domínio decide o que eles significam.
use serde::{Deserialize, Serialize};

use crate::domain::setup::IntegrationKind;

/// Job que publica o snapshot (combinado com o usuário em 10/12: o job chamado `snapshot`).
const SNAPSHOT_JOB: &str = "snapshot";
/// Variável que o job de snapshot grava no artefato dotenv (`snapshot.env`).
pub const SNAPSHOT_VERSION_VARIABLE: &str = "SNAPSHOT_VERSION";
/// Artefato do job de snapshot com a versão publicada. Quando é um relatório dotenv (`artifacts:reports:dotenv`), o GitLab
/// não deixa baixá-lo pela API e a versão sai do log do job.
pub const SNAPSHOT_ARTIFACT: &str = "snapshot.env";
/// Marca das versões de snapshot (`0.7.2-SNAPSHOT.1796909471`).
const SNAPSHOT_VERSION_MARK: &str = "-SNAPSHOT.";

/// Tipo de uma thread aberta, pelo começo do primeiro comentário. Um bot de review escreve, por exemplo,
/// "⚠️ **Warning — ...**" e "💡 **Suggestion — ...**". Chaves para a tela: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ThreadSeverity {
    Blocker,
    Warning,
    Suggestion,
    Other,
}

impl ThreadSeverity {
    /// Ignora emoji, negrito, títulos e colchetes do começo; vale a primeira palavra.
    pub fn of_comment(body: &str) -> Self {
        let start = body.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if start.starts_with("blocker") || start.starts_with("bloqueante") {
            ThreadSeverity::Blocker
        } else if start.starts_with("warning") || start.starts_with("aviso") {
            ThreadSeverity::Warning
        } else if start.starts_with("suggestion") || start.starts_with("sugest") {
            ThreadSeverity::Suggestion
        } else {
            ThreadSeverity::Other
        }
    }
}

/// Threads que ainda pedem resposta (resolvíveis e não resolvidas), por tipo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadCounts {
    pub blockers: u32,
    pub warnings: u32,
    pub suggestions: u32,
    pub others: u32,
}

impl ThreadCounts {
    pub fn add(&mut self, severity: ThreadSeverity) {
        match severity {
            ThreadSeverity::Blocker => self.blockers += 1,
            ThreadSeverity::Warning => self.warnings += 1,
            ThreadSeverity::Suggestion => self.suggestions += 1,
            ThreadSeverity::Other => self.others += 1,
        }
    }
}

/// O que o clique num job faz no GitLab. Chaves para a tela: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobAction {
    /// Dispara o job manual parado.
    Play,
    /// Roda de novo o job que terminou (passou, falhou ou foi cancelado).
    Retry,
    /// Cancela o job que está rodando ou na fila.
    Cancel,
}

impl JobAction {
    /// A ação que cabe ao job pelo estado; esperando os estágios anteriores (`created`) ou pulado, nenhuma.
    pub fn for_status(status: &str) -> Option<Self> {
        match status {
            "manual" => Some(JobAction::Play),
            "success" | "failed" | "canceled" => Some(JobAction::Retry),
            "running" | "pending" | "preparing" | "waiting_for_resource" | "scheduled" => Some(JobAction::Cancel),
            _ => None,
        }
    }
}

/// Job de uma pipeline. O `status` é o do GitLab (success, failed, running, manual...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineJob {
    pub id: u64,
    pub name: String,
    pub stage: String,
    pub status: String,
    /// Job que publica o snapshot (a tela o destaca); definido pelo nome em `new`.
    pub is_snapshot: bool,
    /// O que o clique faz; só na última pipeline de um MR aberto (`MergeRequestOverview::enable_job_actions`).
    pub action: Option<JobAction>,
    /// Falhar (ou ficar esperando o clique, num job manual) não segura a pipeline: o padrão dos jobs manuais no GitLab.
    pub allow_failure: bool,
}

impl PipelineJob {
    pub fn new(id: u64, name: String, stage: String, status: String) -> Self {
        let is_snapshot = name.to_lowercase().contains(SNAPSHOT_JOB);
        Self { id, name, stage, status, is_snapshot, action: None, allow_failure: false }
    }

    pub fn allowing_failure(mut self, allow_failure: bool) -> Self {
        self.allow_failure = allow_failure;
        self
    }

    /// Como o GitLab, o resumo do estágio ignora o job que pode falhar quando ele falhou, foi cancelado ou espera o
    /// clique (um manual opcional ao lado de um job que passou deixa o estágio verde).
    fn is_ignored_in_stage(&self) -> bool {
        self.allow_failure && IGNORABLE_JOB_STATUSES.contains(&self.status.as_str())
    }
}

/// Estados de um job que pode falhar que não contam no resumo do estágio.
const IGNORABLE_JOB_STATUSES: [&str; 3] = ["failed", "canceled", "manual"];
/// Estágio que passou com um job opcional que falhou ou foi cancelado: o aviso laranja do GitLab.
const SUCCESS_WITH_WARNINGS: &str = "success_with_warnings";

/// Um estágio da pipeline (um círculo na tela), com os jobs na ordem em que a pipeline os roda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStage {
    pub name: String,
    /// Estado do estágio inteiro, no vocabulário do GitLab (ver `stage_status`).
    pub status: String,
    /// Tem o job de snapshot: a tela destaca o círculo.
    pub has_snapshot: bool,
    pub jobs: Vec<PipelineJob>,
}

impl PipelineStage {
    /// Os jobs ignorados não seguram o estágio; um opcional que falhou ou foi cancelado deixa o "passou" com aviso. Só
    /// com manuais opcionais (ex.: o estágio do snapshot), o estágio fica manual, esperando o clique.
    fn of(name: String, jobs: Vec<PipelineJob>) -> Self {
        let counted: Vec<&PipelineJob> = jobs.iter().filter(|job| !job.is_ignored_in_stage()).collect();
        let has_warnings = jobs.iter().any(|job| job.is_ignored_in_stage() && job.status != "manual");
        let status = match (counted.is_empty(), has_warnings) {
            (true, true) => SUCCESS_WITH_WARNINGS.to_string(),
            (true, false) => stage_status(jobs.iter().map(|job| job.status.as_str())),
            (false, _) => stage_status(counted.iter().map(|job| job.status.as_str())),
        };
        let status = if has_warnings && status == "success" { SUCCESS_WITH_WARNINGS.to_string() } else { status };
        Self { has_snapshot: jobs.iter().any(|job| job.is_snapshot), name, status, jobs }
    }
}

/// Estado de um estágio pelos jobs, como o GitLab resume: rodando, na fila, falhou, cancelado, manual, passou; sem nada
/// disso, o primeiro estado (criado ou pulado).
fn stage_status<'a>(statuses: impl Iterator<Item = &'a str> + Clone) -> String {
    const PRECEDENCE: [(&[&str], &str); 6] = [
        (&["running"], "running"),
        (&["pending", "preparing", "waiting_for_resource", "scheduled"], "pending"),
        (&["failed"], "failed"),
        (&["canceled"], "canceled"),
        (&["manual"], "manual"),
        (&["success"], "success"),
    ];
    PRECEDENCE
        .iter()
        .find(|(group, _)| statuses.clone().any(|status| group.contains(&status)))
        .map(|(_, status)| status.to_string())
        .or_else(|| statuses.clone().next().map(str::to_string))
        .unwrap_or_else(|| "created".into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
    pub id: u64,
    pub status: String,
    /// De onde veio (push, merge_request_event, web...).
    pub source: Option<String>,
    pub url: String,
    pub created_at: String,
    pub stages: Vec<PipelineStage>,
}

impl PipelineSummary {
    /// Agrupa os jobs por estágio, na ordem em que a pipeline os roda (`jobs` já vem nessa ordem).
    pub fn new(id: u64, status: String, source: Option<String>, url: String, created_at: String, jobs: Vec<PipelineJob>) -> Self {
        let mut grouped: Vec<(String, Vec<PipelineJob>)> = Vec::new();
        for job in jobs {
            match grouped.iter_mut().find(|(name, _)| *name == job.stage) {
                Some((_, stage_jobs)) => stage_jobs.push(job),
                None => grouped.push((job.stage.clone(), vec![job])),
            }
        }
        let stages = grouped.into_iter().map(|(name, jobs)| PipelineStage::of(name, jobs)).collect();
        Self { id, status, source, url, created_at, stages }
    }

    pub fn jobs(&self) -> impl Iterator<Item = &PipelineJob> {
        self.stages.iter().flat_map(|stage| &stage.jobs)
    }

    pub fn snapshot_job(&self) -> Option<&PipelineJob> {
        self.jobs().find(|job| job.is_snapshot)
    }
}

/// Pipeline ainda andando (ou esperando para andar).
pub fn is_active_status(status: &str) -> bool {
    matches!(status, "created" | "waiting_for_resource" | "preparing" | "pending" | "running" | "scheduled")
}

/// Sinal da última pipeline do MR na barra da conversa. Chaves para a tela: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PipelineSignal {
    Running,
    Success,
    Failed,
}

impl PipelineSignal {
    /// Pela pipeline mais recente; cancelada, pulada ou esperando ação manual não dá sinal.
    pub fn of(pipelines: &[PipelineSummary]) -> Option<Self> {
        let latest = pipelines.first()?;
        match latest.status.as_str() {
            status if is_active_status(status) => Some(Self::Running),
            "success" => Some(Self::Success),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// Snapshot do MR: o estado do job mais recente e a última versão publicada (que pode ser de uma pipeline anterior).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotBuild {
    pub pipeline_id: u64,
    pub job_id: u64,
    pub status: String,
    pub version: Option<String>,
}

/// Prefixos que marcam um MR como rascunho no título: o GitLab 14 lê o rascunho do título (`WIP` é o nome antigo).
const DRAFT_TITLE_PREFIXES: [&str; 5] = ["draft:", "[draft]", "(draft)", "wip:", "[wip]"];
/// Prefixo que o Orquestra põe para marcar o rascunho.
const DRAFT_TITLE_PREFIX: &str = "Draft: ";

/// Título com ou sem o prefixo de rascunho: marcar não repete o prefixo; desmarcar tira todos os que houver.
pub fn draft_title(title: &str, draft: bool) -> String {
    let mut bare = title.trim();
    while let Some(prefix) = DRAFT_TITLE_PREFIXES.iter().find(|prefix| bare.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix))) {
        bare = bare[prefix.len()..].trim_start();
    }
    if draft {
        format!("{DRAFT_TITLE_PREFIX}{bare}")
    } else {
        bare.to_string()
    }
}

/// Um MR da conversa, como a aba mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRequestOverview {
    /// Caminho do projeto no host (`grupo/projeto`).
    pub project: String,
    /// GitLab ou GitHub: a tela mostra o `!` ou o `#` e o nome do host.
    pub code_host: IntegrationKind,
    /// Número do MR (o `!123` do GitLab) ou do pull request (o `#123` do GitHub).
    pub iid: u64,
    pub title: String,
    pub url: String,
    /// opened, merged, closed.
    pub state: String,
    pub draft: bool,
    pub source_branch: String,
    pub target_branch: String,
    pub threads: ThreadCounts,
    /// Últimas pipelines do MR, da mais recente para a mais antiga.
    pub pipelines: Vec<PipelineSummary>,
    pub snapshot: Option<SnapshotBuild>,
    /// MR aberto ainda sem pipeline: a tela oferece iniciar uma (com pipeline, os jobs dela têm as ações).
    pub can_start_pipeline: bool,
    pub pipeline_signal: Option<PipelineSignal>,
    /// MR aberto: quantos commits a branch alvo tem que a da tarefa não tem (a branch da tarefa está atrás). Sem número, o
    /// GitLab não informou (ou o MR não está aberto).
    pub behind_target_commits: Option<u32>,
}

impl MergeRequestOverview {
    /// Os jobs da última pipeline ganham a ação que cabe a cada um, se o MR está aberto; as anteriores ficam só para
    /// consulta. Também decide se cabe iniciar uma pipeline (MR aberto sem nenhuma).
    pub fn enable_job_actions(&mut self) {
        let is_open = self.is_open();
        self.can_start_pipeline = is_open && self.pipelines.is_empty();
        let Some(latest) = self.pipelines.first_mut().filter(|_| is_open) else { return };
        for job in latest.stages.iter_mut().flat_map(|stage| &mut stage.jobs) {
            job.action = JobAction::for_status(&job.status);
        }
    }

    /// Job da última pipeline que aceita a ação pedida (a tela pode estar desatualizada).
    pub fn actionable_job(&self, job_id: u64, action: JobAction) -> Option<&PipelineJob> {
        self.pipelines.first()?.jobs().find(|job| job.id == job_id && job.action == Some(action))
    }

    /// O MR conta como entrega enquanto está aberto ou depois de aceito; fechado sem aceite, não.
    pub fn counts_as_delivered(&self) -> bool {
        matches!(self.state.as_str(), "opened" | "merged")
    }

    /// Aberto: aceita pipeline, rascunho e fechar; aceito ou fechado, a aba só mostra.
    pub fn is_open(&self) -> bool {
        self.state == "opened"
    }
}

/// Versão do artefato dotenv do snapshot (`SNAPSHOT_VERSION=0.7.2-SNAPSHOT.1796909471`).
pub fn snapshot_version(dotenv: &str) -> Option<String> {
    dotenv.lines().find_map(|line| {
        let (name, value) = line.trim().split_once('=')?;
        (name.trim() == SNAPSHOT_VERSION_VARIABLE).then(|| value.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty())
    })
}

/// Versão publicada, lida do log do job de snapshot: a última no formato `X.Y.Z-SNAPSHOT.N` (a do push da imagem).
pub fn snapshot_version_in_log(log: &str) -> Option<String> {
    log.match_indices(SNAPSHOT_VERSION_MARK).filter_map(|(at, _)| version_around(log, at)).last()
}

/// A versão em volta da marca: números e pontos antes, letras, números e pontos depois.
fn version_around(text: &str, mark_at: usize) -> Option<String> {
    let before = &text[..mark_at];
    let start = before.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map_or(0, |i| i + 1);
    let after = &text[mark_at + SNAPSHOT_VERSION_MARK.len()..];
    let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.')).unwrap_or(after.len());
    let (base, build) = (before[start..].trim_matches('.'), after[..end].trim_end_matches('.'));
    let is_semver = base.split('.').count() == 3 && base.split('.').all(|part| !part.is_empty());
    (is_semver && !build.is_empty()).then(|| format!("{base}{SNAPSHOT_VERSION_MARK}{build}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_draft_lives_in_the_title_prefix() {
        assert_eq!(draft_title(" [CLOUD-1] - Ajuste ", true), "Draft: [CLOUD-1] - Ajuste");
        assert_eq!(draft_title("Draft: [CLOUD-1] - Ajuste", true), "Draft: [CLOUD-1] - Ajuste");
        assert_eq!(draft_title("[CLOUD-1] - Ajuste", false), "[CLOUD-1] - Ajuste");
        assert_eq!(draft_title("Draft: [CLOUD-1] - Ajuste", false), "[CLOUD-1] - Ajuste");
        assert_eq!(draft_title("[Draft] WIP: Ajuste", false), "Ajuste", "tira todos os prefixos");
        assert_eq!(draft_title("draft:Ajuste", true), "Draft: Ajuste");
        assert_eq!(draft_title("Drafts de e-mail", false), "Drafts de e-mail", "só o prefixo inteiro conta");
    }

    use super::*;

    fn job(id: u64, name: &str, status: &str) -> PipelineJob {
        PipelineJob::new(id, name.into(), "deploy".into(), status.into())
    }

    fn pipeline(id: u64, status: &str, jobs: Vec<PipelineJob>) -> PipelineSummary {
        PipelineSummary::new(id, status.into(), Some("push".into()), String::new(), String::new(), jobs)
    }

    fn staged(id: u64, name: &str, stage: &str, status: &str) -> PipelineJob {
        PipelineJob::new(id, name.into(), stage.into(), status.into())
    }

    fn merge_request(state: &str, pipelines: Vec<PipelineSummary>) -> MergeRequestOverview {
        MergeRequestOverview {
            project: "grupo/app".into(),
            code_host: IntegrationKind::Gitlab,
            iid: 1,
            title: String::new(),
            url: String::new(),
            state: state.into(),
            draft: false,
            source_branch: "fix/CLOUD-1".into(),
            target_branch: "develop".into(),
            threads: ThreadCounts::default(),
            pipelines,
            snapshot: None,
            can_start_pipeline: false,
            pipeline_signal: None,
            behind_target_commits: None,
        }
    }

    #[test]
    fn threads_are_classified_by_the_first_word_of_the_comment() {
        assert_eq!(ThreadSeverity::of_comment("⚠️ **Warning — Cobertura do filtro**"), ThreadSeverity::Warning);
        assert_eq!(ThreadSeverity::of_comment("💡 **Suggestion — Validação no canário**"), ThreadSeverity::Suggestion);
        assert_eq!(ThreadSeverity::of_comment("🚫 **Blocker — Quebra o build**"), ThreadSeverity::Blocker);
        assert_eq!(ThreadSeverity::of_comment("[BLOCKER] falta tratar o caixa fechado"), ThreadSeverity::Blocker);
        assert_eq!(ThreadSeverity::of_comment("Poderia renomear?"), ThreadSeverity::Other);
        let mut counts = ThreadCounts::default();
        [ThreadSeverity::Warning, ThreadSeverity::Warning, ThreadSeverity::Other].into_iter().for_each(|s| counts.add(s));
        assert_eq!((counts.warnings, counts.others, counts.blockers), (2, 1, 0));
    }

    #[test]
    fn the_snapshot_version_comes_from_the_dotenv_artifact() {
        assert_eq!(snapshot_version("SNAPSHOT_VERSION=0.7.2-SNAPSHOT.1796909471\n").as_deref(), Some("0.7.2-SNAPSHOT.1796909471"));
        assert_eq!(snapshot_version("OUTRA=1\nSNAPSHOT_VERSION = \"1.0-SNAPSHOT.2\"").as_deref(), Some("1.0-SNAPSHOT.2"));
        assert_eq!(snapshot_version("SNAPSHOT_VERSION="), None);
        assert!(job(1, "deploy-snapshot", "success").is_snapshot);
    }

    #[test]
    fn the_snapshot_version_is_found_in_the_job_log() {
        let log = "$ CUR_VERSION=0.7.1\n0.7.2-SNAPSHOT.1796909471\n> app@0.7.2-SNAPSHOT.1796909471 build\n\
                   #22 pushing manifest for docker.io/exemplo/app:0.7.2-SNAPSHOT.1796909471@sha256:f999\n\
                   $ echo \"SNAPSHOT_VERSION=$VERSION\" > snapshot.env";
        assert_eq!(snapshot_version_in_log(log).as_deref(), Some("0.7.2-SNAPSHOT.1796909471"));
        assert_eq!(snapshot_version_in_log("sem versão -SNAPSHOT. aqui"), None);
        assert_eq!(snapshot_version_in_log("2-SNAPSHOT.9"), None);
    }

    #[test]
    fn the_signal_follows_the_latest_pipeline() {
        assert_eq!(PipelineSignal::of(&[]), None);
        assert_eq!(PipelineSignal::of(&[pipeline(2, "pending", vec![]), pipeline(1, "failed", vec![])]), Some(PipelineSignal::Running));
        assert_eq!(PipelineSignal::of(&[pipeline(2, "failed", vec![]), pipeline(1, "success", vec![])]), Some(PipelineSignal::Failed));
        assert_eq!(PipelineSignal::of(&[pipeline(2, "canceled", vec![])]), None);
    }

    #[test]
    fn jobs_are_grouped_by_stage_and_each_stage_sums_up_its_jobs() {
        let jobs = vec![
            staged(1, "lint", "lint", "success"),
            staged(2, "test:unit", "test", "success"),
            staged(3, "test:e2e", "test", "failed"),
            staged(4, "sonar", "sonar", "running"),
            staged(5, "snapshot", "snapshot", "manual"),
        ];
        let summary = pipeline(9, "running", jobs);
        let stages: Vec<(&str, &str, usize, bool)> =
            summary.stages.iter().map(|s| (s.name.as_str(), s.status.as_str(), s.jobs.len(), s.has_snapshot)).collect();
        assert_eq!(stages, [("lint", "success", 1, false), ("test", "failed", 2, false), ("sonar", "running", 1, false), ("snapshot", "manual", 1, true)]);
        assert_eq!(summary.snapshot_job().map(|job| job.id), Some(5));
        assert_eq!(stage_status(["success", "skipped"].into_iter()), "success");
        assert_eq!(stage_status(["skipped"].into_iter()), "skipped");
        assert_eq!(stage_status(["created", "pending"].into_iter()), "pending");
    }

    #[test]
    fn optional_jobs_do_not_hold_the_stage_back_like_in_gitlab() {
        let optional = |id, status: &str| staged(id, "verificar enums", "test", status).allowing_failure(true);
        let stage_of = |jobs: Vec<PipelineJob>| pipeline(9, "success", jobs).stages[0].status.clone();
        assert_eq!(stage_of(vec![optional(1, "manual"), staged(2, "test", "test", "success")]), "success");
        assert_eq!(stage_of(vec![optional(1, "failed"), staged(2, "test", "test", "success")]), "success_with_warnings");
        assert_eq!(stage_of(vec![optional(1, "failed")]), "success_with_warnings", "o lint opcional que falhou fica laranja");
        assert_eq!(stage_of(vec![optional(1, "failed"), staged(2, "test", "test", "failed")]), "failed");
        assert_eq!(stage_of(vec![staged(1, "verificar enums", "test", "manual"), staged(2, "test", "test", "success")]), "manual", "manual obrigatório segura");
        assert_eq!(stage_of(vec![optional(1, "manual"), staged(2, "test", "test", "running")]), "running");
        assert_eq!(stage_of(vec![optional(1, "manual")]), "manual", "só com o opcional, mostra o estado dele");
    }

    #[test]
    fn only_the_latest_pipeline_of_an_open_merge_request_has_job_actions() {
        let jobs = vec![
            staged(10, "lint", "lint", "failed"),
            staged(11, "sonar", "sonar", "running"),
            staged(12, "snapshot", "snapshot", "manual"),
            staged(13, "deploy", "deploy", "created"),
        ];
        let latest = pipeline(2, "manual", jobs);
        let older = pipeline(1, "success", vec![staged(5, "lint", "lint", "success")]);
        let mut open = merge_request("opened", vec![latest.clone(), older.clone()]);
        open.enable_job_actions();
        let actions: Vec<Option<JobAction>> = open.pipelines[0].jobs().map(|job| job.action).collect();
        assert_eq!(actions, [Some(JobAction::Retry), Some(JobAction::Cancel), Some(JobAction::Play), None]);
        assert!(open.pipelines[1].jobs().all(|job| job.action.is_none()), "pipelines anteriores só para consulta");
        assert!(!open.can_start_pipeline);
        assert!(open.actionable_job(12, JobAction::Play).is_some());
        assert!(open.actionable_job(12, JobAction::Retry).is_none(), "a ação tem de ser a que cabe ao job");
        assert!(open.actionable_job(5, JobAction::Retry).is_none(), "job de pipeline antiga não roda");

        let mut merged = merge_request("merged", vec![latest]);
        merged.enable_job_actions();
        assert!(merged.pipelines[0].jobs().all(|job| job.action.is_none()));
        let mut without_pipeline = merge_request("opened", Vec::new());
        without_pipeline.enable_job_actions();
        assert!(without_pipeline.can_start_pipeline);
        assert_eq!(serde_json::to_value(JobAction::Play).unwrap(), serde_json::json!("play"));
    }
}
