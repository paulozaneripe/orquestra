//! Caso de uso da aba MRs: os merge requests (GitLab) e pull requests (GitHub) das branches da conversa (as dos
//! repositórios das execuções) e as ações neles. Só MRs dessas branches: a aba não vira um navegador do host.
use std::sync::Arc;

use serde::Serialize;

use crate::application::error::AppError;
use crate::application::ports::{ConversationRepository, IntegrationAccess, MergeRequestTracker};
use crate::application::tool_hub::IntegrationCredentials;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::merge_request::{JobAction, MergeRequestOverview};
use crate::domain::repository::{latest_per_branch, RunRepository};
use crate::domain::setup::IntegrationKind;

/// MRs da conversa e os problemas de consulta (um repositório que falhou não esconde os outros).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMergeRequests {
    pub merge_requests: Vec<MergeRequestOverview>,
    pub errors: Vec<String>,
}

/// Uma branch da conversa: o host, o projeto e o nome.
struct ConversationBranch {
    code_host: IntegrationKind,
    project: String,
    branch: String,
}

pub struct MergeRequestService {
    conversations: Arc<dyn ConversationRepository>,
    credentials: Arc<dyn IntegrationCredentials>,
    /// Um rastreador por host de código.
    trackers: Vec<Arc<dyn MergeRequestTracker>>,
}

impl MergeRequestService {
    pub fn new(
        conversations: Arc<dyn ConversationRepository>,
        credentials: Arc<dyn IntegrationCredentials>,
        trackers: Vec<Arc<dyn MergeRequestTracker>>,
    ) -> Self {
        Self { conversations, credentials, trackers }
    }

    /// MRs que saem das branches da conversa, consultados em paralelo por repositório.
    pub async fn list(&self, conversation_id: &str) -> Result<ConversationMergeRequests, AppError> {
        let branches = self.branches(conversation_id)?;
        let mut overview = ConversationMergeRequests::default();
        let mut tasks = tokio::task::JoinSet::new();
        for (index, branch) in branches.into_iter().enumerate() {
            let (tracker, access) = match (self.tracker(branch.code_host), self.access(branch.code_host, &branch.project)) {
                (Ok(tracker), Ok(access)) => (tracker, access),
                (Err(error), _) | (_, Err(error)) => {
                    overview.errors.push(format!("{}: {}", branch.project, error));
                    continue;
                }
            };
            tasks.spawn(async move {
                let found = tracker.merge_requests(&access, &branch.project, &branch.branch).await;
                (index, branch.project, found)
            });
        }
        let mut results = Vec::new();
        while let Some(joined) = tasks.join_next().await {
            let interrupted = |e| AppError::Internal(format!("{} {e}", tr("consulta dos MRs interrompida:", "MR query interrupted:")));
            results.push(joined.map_err(interrupted)?);
        }
        results.sort_by_key(|(index, _, _)| *index);
        for (_, project, found) in results {
            match found {
                Ok(merge_requests) => overview.merge_requests.extend(merge_requests),
                Err(error) => overview.errors.push(format!("{project}: {error}")),
            }
        }
        Ok(overview)
    }

    /// Clique num job da última pipeline de um MR da conversa: dispara, roda de novo ou cancela, se for a ação que cabe a
    /// ele agora. Devolve a aba atualizada.
    pub async fn run_job(&self, conversation_id: &str, project: &str, iid: u64, job_id: u64, action: JobAction) -> Result<ConversationMergeRequests, AppError> {
        let current = self.list(conversation_id).await?;
        let merge_request = conversation_merge_request(&current, project, iid)?;
        if merge_request.actionable_job(job_id, action).is_none() {
            return Err(AppError::RuleViolated(
                tr(
                    "Esse job mudou de estado no host: atualize a aba e tente de novo.",
                    "This job changed state on the host: refresh the tab and try again.",
                )
                .into(),
            ));
        }
        let (tracker, access) = self.connection(merge_request.code_host, &merge_request.project)?;
        tracker.run_job(&access, &merge_request.project, job_id, action).await.map_err(AppError::RuleViolated)?;
        self.list(conversation_id).await
    }

    /// Pipeline nova na branch de um MR aberto da conversa que ainda não tem nenhuma. Devolve a aba atualizada.
    pub async fn start_pipeline(&self, conversation_id: &str, project: &str, iid: u64) -> Result<ConversationMergeRequests, AppError> {
        let current = self.list(conversation_id).await?;
        let merge_request = conversation_merge_request(&current, project, iid)?;
        if !merge_request.can_start_pipeline {
            return Err(AppError::RuleViolated(
                tr(
                    "Este MR já tem pipeline (ou não está aberto): rode os jobs dela.",
                    "This MR already has a pipeline (or is not open): run its jobs.",
                )
                .into(),
            ));
        }
        let (tracker, access) = self.connection(merge_request.code_host, &merge_request.project)?;
        tracker.start_pipeline(&access, &merge_request.project, &merge_request.source_branch).await.map_err(AppError::RuleViolated)?;
        self.list(conversation_id).await
    }

    /// Marca ou desmarca o rascunho de um MR aberto da conversa. Devolve a aba atualizada.
    pub async fn set_draft(&self, conversation_id: &str, project: &str, iid: u64, draft: bool) -> Result<ConversationMergeRequests, AppError> {
        let current = self.list(conversation_id).await?;
        let merge_request = open_conversation_merge_request(&current, project, iid)?;
        if merge_request.draft != draft {
            let (tracker, access) = self.connection(merge_request.code_host, &merge_request.project)?;
            tracker.set_draft(&access, &merge_request.project, iid, &merge_request.title, draft).await.map_err(AppError::RuleViolated)?;
        }
        self.list(conversation_id).await
    }

    /// Fecha sem merge um MR aberto da conversa (a tela confirma antes). Devolve a aba atualizada, já sem ele.
    pub async fn close(&self, conversation_id: &str, project: &str, iid: u64) -> Result<ConversationMergeRequests, AppError> {
        let current = self.list(conversation_id).await?;
        let merge_request = open_conversation_merge_request(&current, project, iid)?;
        let (tracker, access) = self.connection(merge_request.code_host, &merge_request.project)?;
        tracker.close(&access, &merge_request.project, iid).await.map_err(AppError::RuleViolated)?;
        self.list(conversation_id).await
    }

    fn tracker(&self, code_host: IntegrationKind) -> Result<Arc<dyn MergeRequestTracker>, AppError> {
        let missing = || AppError::Internal(format!("{} {}", tr("sem consulta de MRs para", "no MR lookup for"), code_host.label()));
        self.trackers.iter().find(|tracker| tracker.kind() == code_host).cloned().ok_or_else(missing)
    }

    fn access(&self, code_host: IntegrationKind, project: &str) -> Result<IntegrationAccess, AppError> {
        self.credentials.for_owner(code_host, super::tool_hub::project_owner(project)).map_err(AppError::Internal)?.ok_or_else(|| {
            AppError::RuleViolated(match locale() {
                Locale::PtBr => format!("O {} não está conectado: conecte-o em Configurações > Integrações.", code_host.label()),
                Locale::En => format!("{} is not connected: connect it in Settings > Integrations.", code_host.label()),
            })
        })
    }

    fn connection(&self, code_host: IntegrationKind, project: &str) -> Result<(Arc<dyn MergeRequestTracker>, IntegrationAccess), AppError> {
        Ok((self.tracker(code_host)?, self.access(code_host, project)?))
    }

    /// Conferência do fim da entrega: os repositórios cuja branch ficou sem MR aberto ou aceito no host, com o motivo.
    /// Vazio = todos entregues. Sem como consultar o host, a entrega não é dada como feita.
    pub async fn undelivered(&self, repositories: &[RunRepository]) -> Vec<String> {
        let mut missing = Vec::new();
        for ConversationBranch { code_host, project, branch } in conversation_branches(latest_per_branch(repositories.iter().cloned())) {
            let host = code_host.label();
            let request = if code_host == IntegrationKind::Github { "PR" } else { "MR" };
            let result = match self.connection(code_host, &project) {
                Ok((tracker, access)) => tracker.merge_requests(&access, &project, &branch).await,
                Err(error) => Err(error.to_string()),
            };
            match (result, locale()) {
                (Ok(found), _) if found.iter().any(MergeRequestOverview::counts_as_delivered) => {}
                (Ok(_), Locale::PtBr) => missing.push(format!("{host} · {project}: nenhum {request} aberto ou integrado para a branch {branch}")),
                (Ok(_), Locale::En) => missing.push(format!("{host} · {project}: no open or merged {request} for branch {branch}")),
                (Err(error), Locale::PtBr) => missing.push(format!("{host} · {project}: não foi possível verificar o {request} da branch {branch}. {error}")),
                (Err(error), Locale::En) => missing.push(format!("{host} · {project}: could not check the {request} for branch {branch}. {error}")),
            }
        }
        missing
    }

    /// Host, projeto e branch dos repositórios de todas as execuções da conversa, sem repetir: o MR aberto numa execução
    /// anterior continua aparecendo quando a seguinte mexe só em parte dos repositórios.
    fn branches(&self, conversation_id: &str) -> Result<Vec<ConversationBranch>, AppError> {
        self.conversations
            .get(conversation_id)
            .map_err(AppError::Internal)?
            .ok_or_else(|| AppError::NotFound(format!("{} '{conversation_id}'", tr("conversa", "conversation"))))?;
        let repositories = self.conversations.run_repositories(conversation_id).map_err(AppError::Internal)?;
        Ok(conversation_branches(latest_per_branch(repositories)))
    }
}

/// O MR pedido, se for de uma branch desta conversa (a tela não roda nada fora dela).
fn conversation_merge_request<'a>(current: &'a ConversationMergeRequests, project: &str, iid: u64) -> Result<&'a MergeRequestOverview, AppError> {
    current
        .merge_requests
        .iter()
        .find(|mr| mr.project.eq_ignore_ascii_case(project) && mr.iid == iid)
        .ok_or_else(|| {
            AppError::RuleViolated(match locale() {
                Locale::PtBr => format!("O MR {iid} de {project} não é desta conversa."),
                Locale::En => format!("MR {iid} of {project} does not belong to this conversation."),
            })
        })
}

fn open_conversation_merge_request<'a>(current: &'a ConversationMergeRequests, project: &str, iid: u64) -> Result<&'a MergeRequestOverview, AppError> {
    let merge_request = conversation_merge_request(current, project, iid)?;
    if !merge_request.is_open() {
        return Err(AppError::RuleViolated(match locale() {
            Locale::PtBr => format!("O MR {iid} de {project} não está mais aberto: atualize a aba."),
            Locale::En => format!("MR {iid} of {project} is no longer open: refresh the tab."),
        }));
    }
    Ok(merge_request)
}

fn conversation_branches(repositories: Vec<RunRepository>) -> Vec<ConversationBranch> {
    repositories
        .into_iter()
        .map(|repository| ConversationBranch { code_host: repository.code_host, project: repository.project, branch: repository.branch })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::adapters::outbound::storage::sqlite_conversations::SqliteConversationRepository;
    use crate::domain::conversation::Conversation;
    use crate::domain::merge_request::{PipelineJob, PipelineSummary, ThreadCounts};
    use crate::domain::orchestration::Run;
    use crate::domain::repository::WorkCopyState;

    struct Connected;
    impl IntegrationCredentials for Connected {
        fn access(&self, _: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
            Ok(Some(IntegrationAccess { base_url: "https://gitlab".into(), token: "t".into() }))
        }
    }

    #[derive(Default)]
    struct FakeTracker {
        ran: Mutex<Vec<String>>,
        github: bool,
    }

    fn trackers(tracker: &Arc<FakeTracker>) -> Vec<Arc<dyn MergeRequestTracker>> {
        vec![tracker.clone()]
    }

    #[async_trait]
    impl MergeRequestTracker for FakeTracker {
        fn kind(&self) -> IntegrationKind {
            if self.github { IntegrationKind::Github } else { IntegrationKind::Gitlab }
        }

        async fn merge_requests(&self, _: &IntegrationAccess, project: &str, branch: &str) -> Result<Vec<MergeRequestOverview>, String> {
            if project == "grupo/fora" {
                return Err(format!("Não encontrado no {}", self.kind().label()));
            }
            if project == "grupo/negado" {
                return Ok(Vec::new());
            }
            let pipelines = if project == "grupo/nova" {
                Vec::new()
            } else {
                let job = |id, name: &str, status: &str| PipelineJob::new(id, name.into(), name.into(), status.into());
                let jobs = vec![job(70, "lint", "success"), job(71, "snapshot", "manual")];
                vec![PipelineSummary::new(9, "manual".into(), None, String::new(), String::new(), jobs)]
            };
            let mut overview = MergeRequestOverview {
                project: project.into(),
                code_host: self.kind(),
                iid: 7,
                title: "Ajuste".into(),
                url: String::new(),
                state: "opened".into(),
                draft: true,
                source_branch: branch.into(),
                target_branch: "develop".into(),
                threads: ThreadCounts::default(),
                pipelines,
                snapshot: None,
                can_start_pipeline: false,
                pipeline_signal: None,
                behind_target_commits: None,
            };
            overview.enable_job_actions();
            Ok(vec![overview])
        }

        async fn run_job(&self, _: &IntegrationAccess, project: &str, job_id: u64, action: JobAction) -> Result<(), String> {
            self.ran.lock().unwrap().push(format!("{project} job {job_id} {action:?}"));
            Ok(())
        }

        async fn start_pipeline(&self, _: &IntegrationAccess, project: &str, branch: &str) -> Result<(), String> {
            self.ran.lock().unwrap().push(format!("{project} pipeline {branch}"));
            Ok(())
        }

        async fn set_draft(&self, _: &IntegrationAccess, project: &str, iid: u64, title: &str, draft: bool) -> Result<(), String> {
            self.ran.lock().unwrap().push(format!("{project} !{iid} {title} rascunho {draft}"));
            Ok(())
        }

        async fn close(&self, _: &IntegrationAccess, project: &str, iid: u64) -> Result<(), String> {
            self.ran.lock().unwrap().push(format!("{project} !{iid} fechado"));
            Ok(())
        }
    }

    fn repository(project: &str) -> RunRepository {
        RunRepository {
            project: project.into(),
            code_host: IntegrationKind::Gitlab,
            branch: "fix/CLOUD-1".into(),
            base_branch: None,
            local_path: None,
            needs_clone: false,
            work_copy: None,
            copy_state: WorkCopyState::Removed,
        }
    }

    #[tokio::test]
    async fn lists_the_branches_of_the_conversation_and_runs_only_their_pipelines() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let mut conversation = Conversation::new("planner", Some("default"), "demo", "demo-echo");
        let mut run = Run::new(vec!["developer".into()]);
        run.repositories = vec![repository("grupo/app"), repository("grupo/fora"), repository("grupo/app")];
        conversation.run = Some(run);
        conversations.save(&conversation).unwrap();
        let tracker = Arc::new(FakeTracker::default());
        let service = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&tracker));

        let listed = service.list(&conversation.id).await.unwrap();
        assert_eq!(listed.merge_requests.len(), 1, "o mesmo projeto e branch não repetem");
        assert_eq!(listed.errors, ["grupo/fora: Não encontrado no GitLab"]);

        service.run_job(&conversation.id, "GRUPO/APP", 7, 71, JobAction::Play).await.unwrap();
        service.run_job(&conversation.id, "grupo/app", 7, 70, JobAction::Retry).await.unwrap();
        assert!(service.run_job(&conversation.id, "grupo/app", 7, 71, JobAction::Retry).await.is_err(), "manual só dispara");
        assert!(service.run_job(&conversation.id, "grupo/app", 7, 99, JobAction::Play).await.is_err(), "job de fora da última pipeline");
        assert!(service.run_job(&conversation.id, "grupo/outro", 7, 71, JobAction::Play).await.is_err(), "MR de outra conversa não roda");
        assert!(service.start_pipeline(&conversation.id, "grupo/app", 7).await.is_err(), "com pipeline, rodam os jobs dela");
        assert_eq!(tracker.ran.lock().unwrap().as_slice(), ["grupo/app job 71 Play", "grupo/app job 70 Retry"]);
    }

    #[tokio::test]
    async fn open_merge_requests_of_the_conversation_toggle_the_draft_and_close() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let mut conversation = Conversation::new("planner", Some("default"), "demo", "demo-echo");
        let mut run = Run::new(vec!["developer".into()]);
        run.repositories = vec![repository("grupo/app")];
        conversation.run = Some(run);
        conversations.save(&conversation).unwrap();
        let tracker = Arc::new(FakeTracker::default());
        let service = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&tracker));

        service.set_draft(&conversation.id, "grupo/app", 7, true).await.unwrap();
        service.set_draft(&conversation.id, "grupo/app", 7, false).await.unwrap();
        service.close(&conversation.id, "grupo/app", 7).await.unwrap();
        assert!(service.close(&conversation.id, "grupo/outro", 7).await.is_err(), "MR de outra conversa não fecha");
        let ran = ["grupo/app !7 Ajuste rascunho false", "grupo/app !7 fechado"];
        assert_eq!(tracker.ran.lock().unwrap().as_slice(), ran, "já em rascunho, marcar não muda nada");
    }

    #[tokio::test]
    async fn each_repository_goes_to_the_tracker_of_its_host() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let mut conversation = Conversation::new("planner", Some("default"), "demo", "demo-echo");
        let mut run = Run::new(vec!["developer".into()]);
        run.repositories = vec![repository("grupo/app"), RunRepository { code_host: IntegrationKind::Github, ..repository("ana/site") }];
        conversation.run = Some(run);
        conversations.save(&conversation).unwrap();
        let (gitlab, github) = (Arc::new(FakeTracker::default()), Arc::new(FakeTracker { github: true, ..Default::default() }));
        let service = MergeRequestService::new(conversations.clone(), Arc::new(Connected), vec![gitlab.clone(), github.clone()]);

        let listed = service.list(&conversation.id).await.unwrap();
        let hosts: Vec<_> = listed.merge_requests.iter().map(|mr| (mr.project.as_str(), mr.code_host)).collect();
        assert_eq!(hosts, [("grupo/app", IntegrationKind::Gitlab), ("ana/site", IntegrationKind::Github)]);
        service.close(&conversation.id, "ana/site", 7).await.unwrap();
        assert_eq!(github.ran.lock().unwrap().as_slice(), ["ana/site !7 fechado"]);
        assert!(gitlab.ran.lock().unwrap().is_empty());

        // Sem o rastreador do host, o repositório vira um aviso e os outros continuam.
        let only_gitlab = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&gitlab));
        let listed = only_gitlab.list(&conversation.id).await.unwrap();
        assert_eq!(listed.merge_requests.len(), 1);
        assert!(listed.errors[0].starts_with("ana/site: "), "{:?}", listed.errors);
    }

    #[tokio::test]
    async fn earlier_runs_keep_their_merge_requests_listed() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let mut conversation = Conversation::new("planner", Some("default"), "demo", "demo-echo");
        let mut first = Run::new(vec!["developer".into()]);
        first.repositories = vec![repository("grupo/back"), repository("grupo/front")];
        conversation.run = Some(first);
        conversations.save(&conversation).unwrap();
        let mut second = Run::new(vec!["developer".into()]);
        second.repositories = vec![repository("grupo/front")];
        conversation.run = Some(second);
        conversations.save(&conversation).unwrap();
        let service = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&Arc::default()));

        let listed = service.list(&conversation.id).await.unwrap();
        let projects: Vec<&str> = listed.merge_requests.iter().map(|mr| mr.project.as_str()).collect();
        assert_eq!(projects, ["grupo/front", "grupo/back"], "a execução mais recente primeiro, sem repetir");
    }

    #[tokio::test]
    async fn a_merge_request_without_pipeline_starts_one() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let mut conversation = Conversation::new("planner", Some("default"), "demo", "demo-echo");
        let mut run = Run::new(vec!["developer".into()]);
        run.repositories = vec![repository("grupo/nova")];
        conversation.run = Some(run);
        conversations.save(&conversation).unwrap();
        let tracker = Arc::new(FakeTracker::default());
        let service = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&tracker));
        service.start_pipeline(&conversation.id, "grupo/nova", 7).await.unwrap();
        assert_eq!(tracker.ran.lock().unwrap().as_slice(), ["grupo/nova pipeline fix/CLOUD-1"]);
    }

    #[tokio::test]
    async fn a_delivery_needs_an_open_or_merged_merge_request_on_every_branch() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let service = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&Arc::default()));
        assert!(service.undelivered(&[repository("grupo/app"), repository("grupo/app")]).await.is_empty());
        assert_eq!(
            service.undelivered(&[repository("grupo/app"), repository("grupo/negado"), repository("grupo/fora")]).await,
            [
                "GitLab · grupo/negado: nenhum MR aberto ou integrado para a branch fix/CLOUD-1",
                "GitLab · grupo/fora: não foi possível verificar o MR da branch fix/CLOUD-1. Não encontrado no GitLab"
            ]
        );
    }

    #[tokio::test]
    async fn github_lookup_failure_is_not_a_missing_gitlab_mr() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let github = Arc::new(FakeTracker { github: true, ..Default::default() });
        let service = MergeRequestService::new(conversations, Arc::new(Connected), vec![github]);
        let repo = RunRepository { code_host: IntegrationKind::Github, ..repository("grupo/fora") };
        assert_eq!(
            service.undelivered(&[repo]).await,
            ["GitHub · grupo/fora: não foi possível verificar o PR da branch fix/CLOUD-1. Não encontrado no GitHub"]
        );
    }

    #[test]
    fn the_delivery_check_speaks_english() {
        use crate::domain::locale::with_locale;
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let service = MergeRequestService::new(conversations, Arc::new(Connected), trackers(&Arc::default()));
        // O runtime de uma thread só roda nesta thread, onde vale o idioma do teste.
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let missing = with_locale(Locale::En, || runtime.block_on(service.undelivered(&[repository("grupo/negado")])));
        assert_eq!(missing, ["GitLab · grupo/negado: no open or merged MR for branch fix/CLOUD-1"]);
    }
}
