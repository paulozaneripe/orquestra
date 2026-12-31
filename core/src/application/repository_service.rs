//! Caso de uso dos repositórios locais: as pastas raiz que o usuário indica, os repositórios achados nelas (cada um
//! ligado ao projeto do GitLab pelo remote), a cópia isolada de cada execução da fila e o ambiente git dos agentes
//! (o perfil do Orquestra, aplicado só aos comandos deles).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Mutex;

use crate::application::error::AppError;
use crate::application::ports::{ChangesTarget, DiffRange, RepositoryWorkspace, WorkCopyRequest};
use crate::domain::changes::{ChangesRange, ChangesSource, RepositoryChanges};
use crate::domain::locale::tr;
use crate::application::setup_service::SetupService;
use crate::domain::repository::{
    clone_folder, has_git, normalize_roots, remote_project, ssh_clone_url, work_copy_folder, LocalRepository, PlannedRepository,
    RepositoryRoot, RunRepository, WorkCopyState,
};
use crate::domain::setup::{GitProfile, IntegrationKind};

/// Onde ficam o perfil git e as pastas raiz (a configuração do app).
pub trait GitSettings: Send + Sync {
    fn git_profile(&self) -> Option<GitProfile>;
    fn repository_roots(&self) -> Vec<String>;
    fn save_repository_roots(&self, roots: Vec<String>) -> Result<(), String>;
}

impl GitSettings for SetupService {
    fn git_profile(&self) -> Option<GitProfile> {
        self.status().state.git
    }

    fn repository_roots(&self) -> Vec<String> {
        self.status().state.repository_roots
    }

    fn save_repository_roots(&self, roots: Vec<String>) -> Result<(), String> {
        SetupService::save_repository_roots(self, roots).map(|_| ()).map_err(|error| format!("{error:?}"))
    }
}


/// Pastas raiz e repositórios achados nelas, para a tela.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryOverview {
    pub roots: Vec<RepositoryRoot>,
    pub repositories: Vec<LocalRepository>,
}

/// Intervalo mínimo entre duas buscas da mesma branch base ao ler as alterações: a leitura automática, enquanto os agentes
/// trabalham, e cliques seguidos em Atualizar não vão ao GitLab a cada poucos segundos.
const BASE_FETCH_INTERVAL: Duration = Duration::from_secs(30);

pub struct RepositoryService {
    settings: Arc<dyn GitSettings>,
    workspace: Arc<dyn RepositoryWorkspace>,
    /// Última varredura: a lista não muda sozinha, só quando o usuário troca as pastas ou pede para procurar de novo.
    overview: Mutex<Option<RepositoryOverview>>,
    /// Última busca de cada branch base, por pasta (`refresh_base`).
    base_fetched_at: Mutex<HashMap<(PathBuf, String), Instant>>,
    /// Pasta dos arquivos de configuração git de cada host (identidade dos commits nos repositórios daquele host).
    git_config_dir: Option<PathBuf>,
}

impl RepositoryService {
    pub fn new(settings: Arc<dyn GitSettings>, workspace: Arc<dyn RepositoryWorkspace>) -> Self {
        Self { settings, workspace, overview: Mutex::default(), base_fetched_at: Mutex::default(), git_config_dir: None }
    }

    /// Com a pasta, cada repositório recebe a identidade do host do seu remote; sem ela, vale a do primeiro host.
    pub fn with_git_config_dir(mut self, dir: PathBuf) -> Self {
        self.git_config_dir = Some(dir);
        self
    }

    /// Pastas raiz e repositórios; varre na primeira vez.
    pub async fn overview(&self) -> RepositoryOverview {
        let mut overview = self.overview.lock().await;
        if overview.is_none() {
            *overview = Some(self.scan().await);
        }
        overview.clone().unwrap_or_default()
    }

    /// Procura os repositórios de novo (o usuário clonou ou moveu algum).
    pub async fn rescan(&self) -> RepositoryOverview {
        let mut overview = self.overview.lock().await;
        let scanned = self.scan().await;
        *overview = Some(scanned.clone());
        scanned
    }

    /// Troca as pastas raiz e procura os repositórios nelas.
    pub async fn set_roots(&self, roots: &[String]) -> Result<RepositoryOverview, AppError> {
        self.settings.save_repository_roots(normalize_roots(roots)).map_err(AppError::Internal)?;
        Ok(self.rescan().await)
    }

    /// Variáveis do perfil git do Orquestra para os processos dos agentes; vazio antes da configuração do git. Grava antes
    /// o arquivo de configuração de cada host, que o git inclui pelo remote do repositório (um arquivo que não pôde ser
    /// gravado só deixa aquele host com a identidade do primeiro).
    pub fn agent_git_env(&self) -> Vec<(String, String)> {
        let Some(profile) = self.settings.git_profile() else { return Vec::new() };
        let config_dir = self.git_config_dir.as_deref();
        if let Some(dir) = config_dir {
            write_host_git_configs(dir, &profile);
        }
        profile.agent_git_env(&self.workspace.ssh_program(), config_dir)
    }

    /// Repositório local de um projeto (`grupo/projeto`), pela última varredura; com o host, só um desse host.
    pub async fn find_by_project(&self, project: &str, code_host: Option<IntegrationKind>) -> Option<LocalRepository> {
        let overview = self.overview().await;
        overview.repositories.into_iter().find(|repository| {
            repository.project.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(project))
                && code_host.is_none_or(|host| repository.code_host == Some(host))
        })
    }

    /// Host de código de um projeto do plano: o que o Planejador escreveu; senão o do repositório local do projeto; senão o
    /// primeiro conectado (o GitLab, quando os dois estão).
    async fn code_host_of(&self, planned: &PlannedRepository) -> IntegrationKind {
        if let Some(host) = planned.host {
            return host;
        }
        if let Some(host) = self.find_by_project(&planned.project, None).await.and_then(|local| local.code_host) {
            return host;
        }
        let profile = self.settings.git_profile();
        profile.and_then(|profile| profile.identities.first().map(|identity| identity.kind)).unwrap_or(IntegrationKind::Gitlab)
    }

    /// Pastas raiz, para o Planejador ler os repositórios antes de escolher.
    pub fn repository_roots(&self) -> Vec<String> {
        self.settings.repository_roots()
    }

    /// Repositórios escolhidos no plano, cada um com a pasta local (ou onde será clonado).
    pub async fn plan_repositories(&self, planned: Vec<PlannedRepository>) -> Vec<RunRepository> {
        let mut repositories = Vec::new();
        for planned in planned {
            let code_host = self.code_host_of(&planned).await;
            let mut repository = RunRepository {
                project: planned.project,
                code_host,
                branch: planned.branch,
                base_branch: planned.base,
                local_path: None,
                needs_clone: false,
                work_copy: None,
                copy_state: WorkCopyState::Pending,
            };
            self.locate(&mut repository).await;
            repositories.push(repository);
        }
        repositories
    }

    /// Onde está o repositório local do projeto; sem pasta local, onde ele será clonado (na primeira pasta raiz que existe).
    pub async fn locate(&self, repository: &mut RunRepository) {
        if let Some(local) = self.find_by_project(&repository.project, Some(repository.code_host)).await {
            repository.local_path = Some(local.path);
            repository.needs_clone = false;
            return;
        }
        let overview = self.overview().await;
        let root = overview.roots.iter().find(|root| root.found);
        repository.local_path = root.map(|root| clone_folder(&root.path, &repository.project).display().to_string());
        repository.needs_clone = true;
    }

    /// Abre a cópia isolada do repositório na execução: reaproveita a cópia mantida da mesma branch (uma execução anterior
    /// deixou alterações nela); senão clona o projeto (se preciso), atualiza o repositório pelo GitLab e cria a cópia.
    pub async fn open_copy(&self, repository: &mut RunRepository, run_id: &str) -> Result<(), String> {
        repository.check_ready()?;
        let local = repository.local_path.clone().unwrap_or_default();
        if !repository.needs_clone {
            if let Some(kept) = self.workspace.find_work_copy(&local, &repository.branch).await {
                repository.work_copy = Some(kept.display().to_string());
                repository.copy_state = WorkCopyState::Open;
                return Ok(());
            }
        }
        let env = self.agent_git_env();
        if repository.needs_clone {
            let profile = self.settings.git_profile();
            let identity = profile.as_ref().and_then(|profile| profile.identity(repository.code_host));
            let host = identity.map(|identity| identity.host.clone()).ok_or(tr(
                "Configure o Git com a chave SSH do host do projeto antes de cloná-lo.",
                "Set up Git with the SSH key of the project's host before cloning it.",
            ))?;
            self.workspace.clone_repository(&ssh_clone_url(&host, &repository.project), Path::new(&local), &env).await?;
            repository.needs_clone = false;
            self.rescan().await;
        }
        let folder = work_copy_folder(&local, run_id);
        let request = WorkCopyRequest {
            repository: &local,
            folder: &folder,
            branch: &repository.branch,
            base_branch: repository.base_branch.as_deref(),
            env: &env,
        };
        self.workspace.open_work_copy(request).await?;
        repository.work_copy = Some(folder.display().to_string());
        repository.copy_state = WorkCopyState::Open;
        Ok(())
    }

    /// Aba Alterações: o que cada repositório mudou em relação à base, com os commits da branch. Com a cópia ainda em
    /// disco, ela como está (com o que falta commitar); sem ela (fechada ou por abrir), os commits da branch no
    /// repositório local. Um intervalo pedido (por projeto) vale só se servir para os commits da branch
    /// (`ChangesRange::checked_against`).
    pub async fn changes(&self, repositories: &[RunRepository], ranges: &HashMap<String, ChangesRange>) -> Vec<RepositoryChanges> {
        let mut all = Vec::with_capacity(repositories.len());
        for repository in repositories {
            let base = repository.base_branch.as_deref();
            // Uma cópia que o git já largou pode ficar em disco (pasta presa no Windows na remoção): rodado nela, o git sai do
            // repositório e só responde com a ajuda do comando. Sem o `.git`, ela vale como fechada.
            let copy = repository.work_copy.as_deref().map(Path::new).filter(|folder| has_git(folder));
            let local = repository.local_path.as_deref().map(Path::new).filter(|folder| folder.is_dir());
            let place = match (copy, local) {
                // Antes de a cópia abrir, a branch de uma execução anterior já mostra o que foi commitado.
                (_, Some(local)) if repository.copy_state == WorkCopyState::Pending && self.workspace.has_branch(local, &repository.branch).await => {
                    Ok((ChangesSource::BranchBeforeCopy, local, ChangesTarget::Branch(&repository.branch)))
                }
                _ if repository.copy_state == WorkCopyState::Pending => {
                    Err(tr("A cópia isolada abre quando o plano é aprovado.", "The isolated copy opens when the plan is approved."))
                }
                (Some(copy), _) => Ok((ChangesSource::WorkCopy, copy, ChangesTarget::WorkingTree)),
                (None, Some(local)) => Ok((ChangesSource::Branch, local, ChangesTarget::Branch(&repository.branch))),
                (None, None) => Err(tr("O repositório local deste projeto não foi encontrado.", "The local repository of this project was not found.")),
            };
            let mut changes = RepositoryChanges {
                project: repository.project.clone(),
                branch: repository.branch.clone(),
                base_branch: repository.base_branch.clone(),
                source: ChangesSource::Unavailable,
                files: Vec::new(),
                error: None,
                commits: Vec::new(),
                range: ChangesRange::default(),
            };
            match place {
                Err(reason) => changes.error = Some(reason.to_string()),
                Ok((mut source, mut folder, mut target)) => loop {
                    changes.source = source;
                    if let Some(base) = base {
                        self.refresh_base(folder, base).await;
                    }
                    // Sem a lista de commits, o diff ainda sai (base até a versão atual).
                    changes.commits = self.workspace.commits(folder, base, target).await.unwrap_or_default();
                    changes.range = ranges.get(&repository.project).map(|range| range.checked_against(&changes.commits)).unwrap_or_default();
                    let range = DiffRange { from: changes.range.from.as_deref(), to: changes.range.to.as_deref() };
                    let result = self.workspace.changes(folder, base, target, range).await;
                    // A publicação pode remover a cópia durante a leitura. Recalcule o intervalo
                    // na branch local uma única vez, sem misturar commits das duas fontes.
                    if source == ChangesSource::WorkCopy && !has_git(folder) {
                        if let Some(repo) = local {
                            source = ChangesSource::Branch;
                            folder = repo;
                            target = ChangesTarget::Branch(&repository.branch);
                            continue;
                        }
                    }
                    match result {
                        Ok(files) => changes.files = files,
                        Err(error) => changes.error = Some(error),
                    }
                    break;
                }
            }
            all.push(changes);
        }
        all
    }

    /// Traz a versão mais nova da branch base antes de comparar. Sem isso, o diff e os commits seguem a base da última busca:
    /// depois do merge do MR, a aba continuaria mostrando a branch inteira. Uma falha (sem rede, sem acesso) não impede a
    /// leitura, que compara com a base que já está no repositório; a próxima tentativa espera o mesmo intervalo.
    async fn refresh_base(&self, folder: &Path, base: &str) {
        let key = (folder.to_path_buf(), base.to_string());
        {
            let mut fetched_at = self.base_fetched_at.lock().await;
            if fetched_at.get(&key).is_some_and(|at| at.elapsed() < BASE_FETCH_INTERVAL) {
                return;
            }
            fetched_at.insert(key, Instant::now());
        }
        let _ = self.workspace.fetch_base(folder, base, &self.agent_git_env()).await;
    }

    /// Fecha a cópia no fim da execução: sai se não tiver nada sem commit; a branch fica.
    pub async fn close_copy(&self, repository: &mut RunRepository) -> Result<(), String> {
        let (Some(local), Some(folder)) = (&repository.local_path, &repository.work_copy) else { return Ok(()) };
        if repository.copy_state != WorkCopyState::Open {
            return Ok(());
        }
        let close = self.workspace.close_work_copy(local, Path::new(folder), &self.agent_git_env()).await?;
        repository.copy_state = close.into();
        Ok(())
    }

    async fn scan(&self) -> RepositoryOverview {
        let roots = self.settings.repository_roots();
        let identities = self.settings.git_profile().map(|profile| profile.identities).unwrap_or_default();
        let hosts: Vec<(IntegrationKind, String)> = identities.into_iter().map(|identity| (identity.kind, identity.host)).collect();
        let scan = self.workspace.scan(&roots).await;
        let repositories = scan
            .repositories
            .into_iter()
            .map(|found| {
                let project = found.remote_url.as_deref().and_then(|url| remote_project(url, &hosts));
                LocalRepository {
                    name: Path::new(&found.path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| found.path.clone()),
                    code_host: project.as_ref().map(|(host, _)| *host),
                    project: project.map(|(_, path)| path),
                    remote_url: found.remote_url,
                    path: found.path,
                }
            })
            .collect();
        let roots = roots.into_iter().map(|path| RepositoryRoot { found: !scan.missing_roots.contains(&path), path }).collect();
        RepositoryOverview { roots, repositories }
    }
}

/// Grava o arquivo de configuração git de cada host do perfil, só quando o conteúdo mudou.
fn write_host_git_configs(dir: &Path, profile: &GitProfile) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    for identity in &profile.identities {
        let path = dir.join(identity.git_config_file_name());
        let contents = identity.git_config_file();
        if std::fs::read_to_string(&path).ok().as_deref() != Some(contents.as_str()) {
            let _ = std::fs::write(&path, contents);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex as StdMutex;

    use async_trait::async_trait;
    use chrono::Utc;

    use super::*;
    use std::path::PathBuf;

    use crate::application::ports::{FoundRepository, RepositoryScan};
    use crate::domain::changes::{untracked_file, BranchCommit, ChangedFile};
    use crate::domain::repository::WorkCopyClose;

    fn identity(kind: IntegrationKind, host: &str, public_key_path: &str) -> crate::domain::setup::HostGitIdentity {
        crate::domain::setup::HostGitIdentity {
            kind,
            host: host.into(),
            user_name: "Ana".into(),
            user_email: "ana@x.com".into(),
            public_key_path: public_key_path.into(),
            ssh_account: None,
            signing: None,
        }
    }

    #[derive(Default)]
    pub(crate) struct Settings(StdMutex<Vec<String>>);
    impl GitSettings for Settings {
        fn git_profile(&self) -> Option<GitProfile> {
            let identities = vec![
                identity(IntegrationKind::Gitlab, "gitlab.x.com", "C:/k/id.pub"),
                identity(IntegrationKind::Github, "github.com", "C:/k/gh.pub"),
            ];
            Some(GitProfile { identities, verified_at: Utc::now() })
        }
        fn repository_roots(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
        fn save_repository_roots(&self, roots: Vec<String>) -> Result<(), String> {
            *self.0.lock().unwrap() = roots;
            Ok(())
        }
    }

    /// Repositórios de mentira: cada pasta raiz tem `caixa` (do GitLab) e `pessoal` (de outro servidor); a cópia é só a pasta
    /// criada, e no fim ela sempre fica (como se tivesse alterações).
    #[derive(Default)]
    pub(crate) struct FakeWorkspace {
        pub opened: StdMutex<Vec<(String, PathBuf, String)>>,
        pub cloned: StdMutex<Vec<(String, PathBuf)>>,
        pub fetched_bases: StdMutex<Vec<(PathBuf, String)>>,
    }
    #[async_trait]
    impl RepositoryWorkspace for FakeWorkspace {
        fn ssh_program(&self) -> String {
            "ssh".into()
        }
        async fn scan(&self, roots: &[String]) -> RepositoryScan {
            let cloned = self.cloned.lock().unwrap().clone();
            let repositories = roots
                .iter()
                .filter(|root| root.as_str() != "D:/sumiu")
                .flat_map(|root| {
                    [
                        FoundRepository { path: format!("{root}/caixa"), remote_url: Some("git@gitlab.x.com:cloud/caixa.git".into()) },
                        FoundRepository { path: format!("{root}/pessoal"), remote_url: Some("git@github.com:ana/pessoal.git".into()) },
                    ]
                })
                .chain(cloned.into_iter().map(|(url, folder)| FoundRepository { path: folder.display().to_string(), remote_url: Some(url) }))
                .collect();
            RepositoryScan { repositories, missing_roots: vec!["D:/sumiu".into()] }
        }
        async fn find_work_copy(&self, repository: &str, branch: &str) -> Option<PathBuf> {
            let opened = self.opened.lock().unwrap();
            opened.iter().find(|(r, folder, b)| r == repository && b == branch && folder.is_dir()).map(|(_, folder, _)| folder.clone())
        }
        async fn clone_repository(&self, url: &str, folder: &Path, _: &[(String, String)]) -> Result<(), String> {
            self.cloned.lock().unwrap().push((url.into(), folder.to_path_buf()));
            Ok(())
        }
        async fn open_work_copy(&self, request: WorkCopyRequest<'_>) -> Result<(), String> {
            assert!(request.env.iter().any(|(name, _)| name == "GIT_SSH_COMMAND"), "o fetch usa a chave do perfil");
            self.opened.lock().unwrap().push((request.repository.into(), request.folder.to_path_buf(), request.branch.into()));
            // Em disco só quando a pasta raiz existe (os testes com raiz inventada não criam nada).
            if request.folder.ancestors().nth(3).is_some_and(Path::is_dir) {
                std::fs::create_dir_all(request.folder).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        async fn close_work_copy(&self, _: &str, _: &Path, _: &[(String, String)]) -> Result<WorkCopyClose, String> {
            Ok(WorkCopyClose::KeptWithChanges)
        }
        async fn fetch_base(&self, folder: &Path, base_branch: &str, _: &[(String, String)]) -> Result<(), String> {
            self.fetched_bases.lock().unwrap().push((folder.to_path_buf(), base_branch.into()));
            Ok(())
        }
        async fn changes(&self, folder: &Path, _: Option<&str>, target: ChangesTarget<'_>, range: DiffRange<'_>) -> Result<Vec<ChangedFile>, String> {
            if folder.ends_with("closing-copy") {
                std::fs::remove_file(folder.join(".git")).unwrap();
                return Err("git diff --no-index".into());
            }
            let mut file = untracked_file(folder.display().to_string(), Some(b"x"));
            file.uncommitted = target == ChangesTarget::WorkingTree && range.to.is_none();
            if let Some(to) = range.to {
                file.patch = format!("até {to}");
            }
            Ok(vec![file])
        }
        async fn has_branch(&self, _: &Path, branch: &str) -> bool {
            branch == "feature/CLOUD-1"
        }
        async fn commits(&self, _: &Path, _: Option<&str>, _: ChangesTarget<'_>) -> Result<Vec<BranchCommit>, String> {
            let commit = |hash: &str| BranchCommit { hash: hash.into(), short_hash: hash[..7].into(), subject: "x".into(), author: "a".into(), committed_at: String::new() };
            Ok(vec![commit("bbbbbbb2"), commit("aaaaaaa1")])
        }
    }

    fn planned(project: &str, branch: &str) -> PlannedRepository {
        PlannedRepository { project: project.into(), host: None, branch: branch.into(), base: None }
    }

    #[test]
    fn agent_env_writes_the_identity_file_of_each_host_and_includes_it_by_remote() {
        let dir = std::env::temp_dir().join(format!("orquestra-git-{}", std::process::id()));
        let service =
            RepositoryService::new(Arc::new(Settings::default()), Arc::new(FakeWorkspace::default())).with_git_config_dir(dir.clone());
        let env = service.agent_git_env();
        let github = std::fs::read_to_string(dir.join("github.gitconfig")).unwrap();
        assert!(github.contains("email = \"ana@x.com\"") && dir.join("gitlab.gitconfig").exists());
        let github_file = dir.join("github.gitconfig").to_string_lossy().replace('\\', "/");
        assert!(env.iter().any(|(_, value)| *value == github_file), "o arquivo entra pelo includeIf");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn maps_repositories_to_gitlab_projects_and_opens_copies_next_to_them() {
        let workspace = Arc::new(FakeWorkspace::default());
        let service = RepositoryService::new(Arc::new(Settings::default()), workspace.clone());
        assert_eq!(service.overview().await, RepositoryOverview::default(), "sem pastas raiz, nada");
        let mut without_root = service.plan_repositories(vec![planned("cloud/api", "b")]).await;
        assert_eq!((without_root[0].local_path.as_deref(), without_root[0].needs_clone), (None, true), "sem pasta raiz para clonar");
        assert!(service.open_copy(&mut without_root[0], "r").await.unwrap_err().contains("não há pasta raiz"));

        let overview = service.set_roots(&["C:/repos/".into(), "c:/repos".into(), "D:/sumiu".into()]).await.unwrap();
        assert_eq!(overview.roots, [RepositoryRoot { path: "C:/repos".into(), found: true }, RepositoryRoot { path: "D:/sumiu".into(), found: false }]);
        let projects: Vec<_> = overview.repositories.iter().map(|r| (r.name.as_str(), r.project.as_deref(), r.code_host)).collect();
        assert_eq!(
            projects,
            [("caixa", Some("cloud/caixa"), Some(IntegrationKind::Gitlab)), ("pessoal", Some("ana/pessoal"), Some(IntegrationKind::Github))]
        );

        let mut repositories = service.plan_repositories(vec![planned("Cloud/Caixa", "feature/CLOUD-1"), planned("cloud/api", "feature/CLOUD-1")]).await;
        assert_eq!((repositories[0].local_path.as_deref(), repositories[0].needs_clone), (Some("C:/repos/caixa"), false));
        assert_eq!(repositories[1].local_path.as_deref().map(Path::new), Some(Path::new("C:/repos/api")), "clona na primeira pasta raiz que existe");
        for repository in &mut repositories {
            service.open_copy(repository, "3f9e2a1b-xx").await.unwrap();
            assert_eq!(repository.copy_state, WorkCopyState::Open);
        }
        assert_eq!(repositories[0].work_copy.as_deref().map(Path::new), Some(Path::new("C:/repos/.orquestra/caixa-3f9e2a1b")));
        assert_eq!(workspace.cloned.lock().unwrap()[0].0, "git@gitlab.x.com:cloud/api.git");
        assert!(!repositories[1].needs_clone);
        assert!(service.find_by_project("cloud/api", None).await.is_some(), "o clone entra na lista");

        // Um projeto do GitHub: o host vem do repositório local ou do que o Planejador escreveu, e o clone usa o do GitHub.
        let local = service.plan_repositories(vec![planned("ana/pessoal", "b")]).await;
        assert_eq!((local[0].code_host, local[0].needs_clone), (IntegrationKind::Github, false));
        let mut new = service
            .plan_repositories(vec![PlannedRepository { host: Some(IntegrationKind::Github), ..planned("ana/novo", "b") }])
            .await;
        service.open_copy(&mut new[0], "r2").await.unwrap();
        assert_eq!(workspace.cloned.lock().unwrap()[1].0, "git@github.com:ana/novo.git");
        assert_eq!(workspace.opened.lock().unwrap()[0].2, "feature/CLOUD-1");

        service.close_copy(&mut repositories[0]).await.unwrap();
        assert_eq!(repositories[0].copy_state, WorkCopyState::KeptWithChanges);
    }

    #[tokio::test]
    async fn changes_come_from_the_copy_while_it_exists_and_then_from_the_branch() {
        let service = RepositoryService::new(Arc::new(Settings::default()), Arc::new(FakeWorkspace::default()));
        let dir = std::env::temp_dir().join(format!("orquestra-changes-{}", uuid::Uuid::new_v4()));
        let (local, copy) = (dir.join("caixa"), dir.join(".orquestra").join("caixa-1"));
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join(".git"), "gitdir: x").unwrap();
        std::fs::create_dir_all(&local).unwrap();
        // Cópia que o git largou, com a pasta vazia ainda em disco.
        let emptied_copy = dir.join(".orquestra").join("vazia");
        std::fs::create_dir_all(&emptied_copy).unwrap();
        let repository = |state: WorkCopyState, copy_folder: Option<&Path>| RunRepository {
            project: "cloud/caixa".into(),
            code_host: IntegrationKind::Gitlab,
            branch: "feature/CLOUD-1".into(),
            base_branch: Some("develop".into()),
            local_path: Some(local.display().to_string()),
            needs_clone: false,
            work_copy: copy_folder.map(|folder| folder.display().to_string()),
            copy_state: state,
        };
        let closing = dir.join(".orquestra").join("closing-copy");
        std::fs::create_dir_all(&closing).unwrap();
        std::fs::write(closing.join(".git"), "gitdir: x").unwrap();
        let retried = service.changes(&[repository(WorkCopyState::Open, Some(&closing))], &HashMap::new()).await;
        assert_eq!(retried[0].source, ChangesSource::Branch);
        assert!(retried[0].error.is_none());
        assert_eq!(retried[0].files[0].path, local.display().to_string());
        let removed_copy = dir.join(".orquestra").join("saiu");
        let found = service
            .changes(
                &[
                    repository(WorkCopyState::KeptWithChanges, Some(&copy)),
                    repository(WorkCopyState::Removed, Some(&removed_copy)),
                    repository(WorkCopyState::Open, Some(&emptied_copy)),
                    repository(WorkCopyState::Pending, None),
                    RunRepository { branch: "feature/CLOUD-2".into(), ..repository(WorkCopyState::Pending, None) },
                ],
                &HashMap::new(),
            )
            .await;
        let sources: Vec<(ChangesSource, bool, bool)> = found.iter().map(|c| (c.source, c.files.first().is_some_and(|f| f.uncommitted), c.error.is_some())).collect();
        assert_eq!(
            sources,
            vec![
                (ChangesSource::WorkCopy, true, false),
                (ChangesSource::Branch, false, false),
                (ChangesSource::Branch, false, false),
                (ChangesSource::BranchBeforeCopy, false, false),
                (ChangesSource::Unavailable, false, true)
            ],
            "pasta da cópia vazia vale como cópia que saiu; antes de a cópia abrir, a branch que já existe; sem ela, o aviso"
        );
        assert_eq!(found[1].files[0].path, local.display().to_string(), "sem a cópia, o diff é no repositório local");
        assert_eq!(found[0].commits.len(), 2);

        // Um intervalo pedido vale se for da branch; senão, o padrão.
        let only = |from: Option<&str>, to: &str| ChangesRange { from: from.map(str::to_string), to: Some(to.to_string()) };
        let ranges = HashMap::from([("cloud/caixa".to_string(), only(Some("aaaaaaa1"), "bbbbbbb2"))]);
        let found = service.changes(&[repository(WorkCopyState::KeptWithChanges, Some(&copy))], &ranges).await;
        assert_eq!((found[0].range.clone(), found[0].files[0].patch.as_str(), found[0].files[0].uncommitted), (only(Some("aaaaaaa1"), "bbbbbbb2"), "até bbbbbbb2", false));
        let ranges = HashMap::from([("cloud/caixa".to_string(), only(None, "fffffff9"))]);
        let found = service.changes(&[repository(WorkCopyState::KeptWithChanges, Some(&copy))], &ranges).await;
        assert_eq!(found[0].range, ChangesRange::default(), "commit de fora da branch volta ao padrão");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn changes_fetch_the_latest_base_at_most_once_per_interval() {
        let workspace = Arc::new(FakeWorkspace::default());
        let service = RepositoryService::new(Arc::new(Settings::default()), workspace.clone());
        let dir = std::env::temp_dir().join(format!("orquestra-base-{}", uuid::Uuid::new_v4()));
        let copy = dir.join(".orquestra").join("caixa-1");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join(".git"), "gitdir: x").unwrap();
        let repository = |base: Option<&str>| RunRepository {
            project: "cloud/caixa".into(),
            code_host: IntegrationKind::Gitlab,
            branch: "feature/CLOUD-1".into(),
            base_branch: base.map(str::to_string),
            local_path: None,
            needs_clone: false,
            work_copy: Some(copy.display().to_string()),
            copy_state: WorkCopyState::Open,
        };
        service.changes(&[repository(Some("develop"))], &HashMap::new()).await;
        service.changes(&[repository(Some("develop")), repository(None)], &HashMap::new()).await;
        assert_eq!(
            *workspace.fetched_bases.lock().unwrap(),
            [(copy.clone(), "develop".to_string())],
            "a segunda leitura logo depois usa a busca da primeira; sem base declarada, nada a buscar"
        );
        service.base_fetched_at.lock().await.values_mut().for_each(|at| *at -= BASE_FETCH_INTERVAL);
        service.changes(&[repository(Some("develop"))], &HashMap::new()).await;
        assert_eq!(workspace.fetched_bases.lock().unwrap().len(), 2, "passado o intervalo, busca de novo");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
