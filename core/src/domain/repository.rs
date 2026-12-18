//! Repositórios locais em que os agentes trabalham: as pastas raiz que o usuário indica, os repositórios achados dentro
//! delas (ligados a um projeto do GitLab ou do GitHub pelo remote), os repositórios que o Planejador escolhe para a tarefa e a cópia
//! isolada (git worktree) de cada um na execução da fila.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::locale::{locale, tr, Locale};
use crate::domain::setup::{HostSshKey, IntegrationKind};

/// Bloco em que o Planejador declara no plano os repositórios da tarefa (a tela o desenha como cartão; o nome também está
/// em desktop/src/config/richBlocks.ts).
pub const REPOSITORIES_BLOCK: &str = "repositories";

/// Pasta oculta das cópias isoladas, ao lado do repositório: o caminho fica do tamanho do da pasta do usuário (projetos
/// com caminhos longos passam do limite de 260 caracteres do Windows numa pasta mais funda), e a varredura não desce em
/// pastas ocultas.
pub const WORK_COPIES_FOLDER: &str = ".orquestra";

/// Repositório git achado numa pasta raiz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRepository {
    /// Nome da pasta do repositório.
    pub name: String,
    pub path: String,
    /// URL do remote `origin`, quando há.
    pub remote_url: Option<String>,
    /// Caminho do projeto no host de código (`grupo/subgrupo/projeto` no GitLab, `dono/repo` no GitHub); `None` quando o
    /// remote é de um servidor que não está conectado.
    pub project: Option<String>,
    /// GitLab ou GitHub, junto com `project`.
    pub code_host: Option<IntegrationKind>,
}

/// Uma pasta raiz e se ela existe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryRoot {
    pub path: String,
    pub found: bool,
}

/// Pasta com o git dentro: uma cópia tem o arquivo `.git` (que o git apaga ao remover a cópia); um repositório, a pasta.
pub fn has_git(folder: &std::path::Path) -> bool {
    folder.join(".git").exists()
}

/// O que acontece com a cópia isolada no fim da execução.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkCopyClose {
    /// Removida; a branch continua no repositório.
    Removed,
    /// Mantida: tem alterações que não foram commitadas e se perderiam.
    KeptWithChanges,
}

/// Situação da cópia isolada de um repositório da execução. As chaves são contrato persistido (banco e interface): não
/// renomear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkCopyState {
    /// Escolhida no plano; a cópia abre quando a fila passa do Planejador.
    #[default]
    Pending,
    Open,
    /// Removida no fim da execução; a branch continua no repositório.
    Removed,
    /// Mantida no fim da execução: tem alterações sem commit.
    KeptWithChanges,
}

impl From<WorkCopyClose> for WorkCopyState {
    fn from(close: WorkCopyClose) -> Self {
        match close {
            WorkCopyClose::Removed => WorkCopyState::Removed,
            WorkCopyClose::KeptWithChanges => WorkCopyState::KeptWithChanges,
        }
    }
}

/// Repositório da tarefa como o Planejador o escreve no bloco do plano.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PlannedRepository {
    /// Caminho do projeto no host de código (`grupo/projeto`).
    pub project: String,
    /// `gitlab` ou `github`; sem ele, vale o do repositório local do projeto ou o único host conectado.
    #[serde(default)]
    pub host: Option<IntegrationKind>,
    pub branch: String,
    /// De onde parte a branch, se ela for nova; sem base, a principal do remote.
    #[serde(default)]
    pub base: Option<String>,
}

/// Branch escolhida pelo usuário no cartão do plano, antes de aprovar (trocar de projeto é um ajuste para o Planejador).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchChoice {
    pub project: String,
    pub branch: String,
    #[serde(default)]
    pub base_branch: Option<String>,
}

/// Repositório da tarefa numa execução: o projeto, a branch, onde está o repositório local e a cópia isolada. Os nomes
/// dos campos são contrato persistido (JSON no banco e interface): não renomear.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRepository {
    pub project: String,
    /// GitLab ou GitHub. As execuções gravadas antes do GitHub eram todas do GitLab.
    #[serde(default = "gitlab")]
    pub code_host: IntegrationKind,
    pub branch: String,
    pub base_branch: Option<String>,
    /// Pasta do repositório local ou, com `needs_clone`, a pasta onde ele será clonado. `None`: o projeto não tem pasta
    /// local e não há pasta raiz onde cloná-lo.
    pub local_path: Option<String>,
    pub needs_clone: bool,
    /// Pasta da cópia isolada, depois de aberta.
    pub work_copy: Option<String>,
    pub copy_state: WorkCopyState,
}

fn gitlab() -> IntegrationKind {
    IntegrationKind::Gitlab
}

/// Um repositório por projeto e branch, ficando o primeiro de cada (com as execuções da mais recente à mais antiga, o
/// da execução mais recente, que traz a cópia atual).
pub fn latest_per_branch(repositories: impl IntoIterator<Item = RunRepository>) -> Vec<RunRepository> {
    let mut unique: Vec<RunRepository> = Vec::new();
    for repository in repositories {
        if !unique.iter().any(|kept| kept.project == repository.project && kept.branch == repository.branch) {
            unique.push(repository);
        }
    }
    unique
}

impl RunRepository {
    /// O mesmo repositório na próxima execução da conversa: mesmo projeto e branch, com a cópia ainda por abrir (a cópia
    /// mantida dessa branch é reaproveitada ao abrir).
    pub fn continued(&self) -> Self {
        Self { work_copy: None, copy_state: WorkCopyState::Pending, ..self.clone() }
    }

    /// Troca a branch e a base (escolha do usuário no cartão do plano).
    pub fn choose_branch(&mut self, branch: &str, base_branch: Option<&str>) {
        self.branch = branch.trim().to_string();
        self.base_branch = base_branch.map(str::trim).filter(|base| !base.is_empty()).map(String::from);
    }

    /// Mesmo projeto (o GitLab não diferencia maiúsculas no caminho).
    pub fn is_project(&self, project: &str) -> bool {
        self.project.eq_ignore_ascii_case(project)
    }

    /// Pronto para abrir a cópia: branch válida e uma pasta para o repositório.
    pub fn check_ready(&self) -> Result<(), String> {
        validate_branch_name(&self.branch).map_err(|problem| match locale() {
            Locale::PtBr => format!("A branch \"{}\" do projeto {} {problem}.", self.branch, self.project),
            Locale::En => format!("The branch \"{}\" of project {} {problem}.", self.branch, self.project),
        })?;
        if let Some(base) = &self.base_branch {
            validate_branch_name(base).map_err(|problem| match locale() {
                Locale::PtBr => format!("A branch base \"{base}\" do projeto {} {problem}.", self.project),
                Locale::En => format!("The base branch \"{base}\" of project {} {problem}.", self.project),
            })?;
        }
        if self.local_path.is_none() {
            return Err(match locale() {
                Locale::PtBr => format!(
                    "O projeto {} não tem pasta local e não há pasta raiz onde cloná-lo: indique uma pasta em Configurações > \
                     Repositórios e aprove de novo.",
                    self.project
                ),
                Locale::En => format!(
                    "Project {} has no local folder and there is no root folder to clone it into: choose a folder in Settings > \
                     Repositories and approve again.",
                    self.project
                ),
            });
        }
        Ok(())
    }
}

/// Lê o último bloco ```repositories do plano. `None`: o plano não declara repositórios; bloco ilegível vira erro.
/// Aceita uma lista ou um objeto só; projetos repetidos contam uma vez.
pub fn parse_planned_repositories(plan: &str) -> Option<Result<Vec<PlannedRepository>, String>> {
    let body = last_fenced_block(plan, REPOSITORIES_BLOCK)?;
    let parsed = serde_json::from_str::<serde_json::Value>(&body)
        .map(|value| if value.is_array() { value } else { serde_json::Value::Array(vec![value]) })
        .and_then(serde_json::from_value::<Vec<PlannedRepository>>)
        .map_err(|error| match locale() {
            Locale::PtBr => format!("o bloco {REPOSITORIES_BLOCK} do plano não é um JSON válido ({error})"),
            Locale::En => format!("the plan's {REPOSITORIES_BLOCK} block is not valid JSON ({error})"),
        });
    Some(parsed.and_then(|planned| {
        let mut repositories: Vec<PlannedRepository> = Vec::new();
        for repository in planned {
            let project = repository.project.trim().trim_matches('/');
            let project = project.strip_suffix(".git").unwrap_or(project).to_string();
            let branch = repository.branch.trim().to_string();
            if project.is_empty() || branch.is_empty() {
                return Err(match locale() {
                    Locale::PtBr => format!("cada item do bloco {REPOSITORIES_BLOCK} precisa de project e branch"),
                    Locale::En => format!("each item of the {REPOSITORIES_BLOCK} block needs project and branch"),
                });
            }
            if repositories.iter().any(|known| known.project.eq_ignore_ascii_case(&project)) {
                continue;
            }
            let base = repository.base.map(|base| base.trim().to_string()).filter(|base| !base.is_empty());
            repositories.push(PlannedRepository { project, host: repository.host, branch, base });
        }
        Ok(repositories)
    }))
}

/// Conteúdo do último bloco cercado (```nome) com esse nome.
fn last_fenced_block(text: &str, name: &str) -> Option<String> {
    let mut found = None;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(language) = line.trim().strip_prefix("```") else { continue };
        let body: Vec<&str> = lines.by_ref().take_while(|line| !line.trim().starts_with("```")).collect();
        if language.trim() == name {
            found = Some(body.join("\n"));
        }
    }
    found
}

/// Regras do git para nome de branch (`git check-ref-format --branch`), para recusar antes de abrir a cópia. Devolve o
/// problema, para compor a mensagem.
pub fn validate_branch_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err(tr("está vazia", "is empty"));
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control() || "~^:?*[\\".contains(c)) {
        return Err(tr(
            "tem espaço ou um caractere que o git não aceita (~ ^ : ? * [ \\)",
            "has a space or a character git does not accept (~ ^ : ? * [ \\)",
        ));
    }
    if name.contains("..") || name.contains("@{") || name.contains("//") || name == "@" {
        return Err(tr("tem uma sequência que o git não aceita (.., @{ ou //)", "has a sequence git does not accept (.., @{ or //)"));
    }
    if name.starts_with(['-', '/']) || name.ends_with(['/', '.']) {
        return Err(tr("não pode começar com - ou / nem terminar com / ou .", "cannot start with - or / nor end with / or ."));
    }
    if name.split('/').any(|part| part.starts_with('.') || part.ends_with(".lock")) {
        return Err(tr("tem uma parte que começa com . ou termina com .lock", "has a part that starts with . or ends with .lock"));
    }
    Ok(())
}

/// Endereço SSH do projeto no host de código (o clone usa a chave do perfil para esse host).
pub fn ssh_clone_url(ssh_host: &str, project: &str) -> String {
    format!("git@{ssh_host}:{project}.git")
}

/// Onde clonar um projeto sem pasta local: na pasta raiz, com o nome do projeto (`C:/repos/caixa-frontend`).
pub fn clone_folder(root: &str, project: &str) -> PathBuf {
    Path::new(root).join(project.rsplit('/').next().unwrap_or(project))
}

/// Caminho do projeto a partir do remote, nos formatos SSH (`git@host:grupo/projeto.git`,
/// `ssh://git@host:porta/grupo/projeto.git`) e HTTP(S), se o remote é de um dos hosts de código conectados (os do perfil
/// git). Remote de outro servidor dá `None`.
pub fn remote_project(remote_url: &str, hosts: &[HostSshKey]) -> Option<(IntegrationKind, String)> {
    let remote = remote_url.trim();
    let (host, path) = if let Some(rest) = remote.strip_prefix("ssh://").or_else(|| remote.strip_prefix("https://")).or_else(|| remote.strip_prefix("http://")) {
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit('@').next()?;
        (host.split(':').next()?, path)
    } else {
        // Forma curta do SSH: usuario@host:caminho
        let (authority, path) = remote.split_once(':')?;
        (authority.rsplit('@').next()?, path)
    };
    let code_host = hosts.iter().find(|key| host.eq_ignore_ascii_case(key.host.trim()))?.kind;
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (path.contains('/') && !path.split('/').any(str::is_empty)).then(|| (code_host, path.to_string()))
}

/// Pastas raiz sem repetição (o Windows não diferencia maiúsculas) e sem barra no fim, na ordem dada.
pub fn normalize_roots(roots: &[String]) -> Vec<String> {
    let mut normalized: Vec<String> = Vec::new();
    for root in roots {
        let root = root.trim().trim_end_matches(['/', '\\']);
        if root.is_empty() || normalized.iter().any(|known| known.eq_ignore_ascii_case(root)) {
            continue;
        }
        normalized.push(root.to_string());
    }
    normalized
}

/// Pasta da cópia isolada de uma execução: ao lado do repositório, em `.orquestra`, com o nome dele e o início do id da
/// execução (`C:/repos/.orquestra/caixa-frontend-3f9e2a1b`).
pub fn work_copy_folder(repository_path: &str, run_id: &str) -> PathBuf {
    let repository = Path::new(repository_path);
    let name = repository.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let short: String = run_id.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
    repository.parent().unwrap_or(repository).join(WORK_COPIES_FOLDER).join(format!("{name}-{short}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_latest_run_keeps_each_project_and_branch() {
        let repository = |project: &str, branch: &str, state: WorkCopyState| RunRepository {
            project: project.into(),
            code_host: IntegrationKind::Gitlab,
            branch: branch.into(),
            base_branch: None,
            local_path: None,
            needs_clone: false,
            work_copy: None,
            copy_state: state,
        };
        let kept = latest_per_branch([
            repository("cloud/front", "feature/CLOUD-1", WorkCopyState::Pending),
            repository("cloud/back", "feature/CLOUD-1", WorkCopyState::Removed),
            repository("cloud/front", "feature/CLOUD-1", WorkCopyState::Removed),
            repository("cloud/front", "fix/CLOUD-2", WorkCopyState::Removed),
        ]);
        let summary: Vec<(&str, &str, WorkCopyState)> = kept.iter().map(|r| (r.project.as_str(), r.branch.as_str(), r.copy_state)).collect();
        assert_eq!(
            summary,
            [
                ("cloud/front", "feature/CLOUD-1", WorkCopyState::Pending),
                ("cloud/back", "feature/CLOUD-1", WorkCopyState::Removed),
                ("cloud/front", "fix/CLOUD-2", WorkCopyState::Removed)
            ]
        );
    }

    use super::*;
    use crate::domain::locale::with_locale;

    #[test]
    fn reads_the_project_and_its_host_from_ssh_and_http_remotes() {
        let key = |kind, host: &str| HostSshKey { kind, host: host.into(), public_key_path: "C:/k/id.pub".into() };
        let hosts = [key(IntegrationKind::Gitlab, "gitlab.empresa.com.br"), key(IntegrationKind::Github, "github.com")];
        for remote in [
            "git@gitlab.empresa.com.br:grupo/sistema/caixa-frontend.git",
            "ssh://git@gitlab.empresa.com.br:2222/grupo/sistema/caixa-frontend.git",
            "https://gitlab.empresa.com.br/grupo/sistema/caixa-frontend.git",
            "https://usuario@GitLab.Empresa.com.br/grupo/sistema/caixa-frontend/",
        ] {
            let expected = Some((IntegrationKind::Gitlab, "grupo/sistema/caixa-frontend".to_string()));
            assert_eq!(remote_project(remote, &hosts), expected, "{remote}");
        }
        let github = Some((IntegrationKind::Github, "ana/projeto".to_string()));
        assert_eq!(remote_project("git@github.com:ana/projeto.git", &hosts), github);
        assert_eq!(remote_project("https://github.com/ana/projeto", &hosts), github);
        assert_eq!(remote_project("git@github.com:ana/projeto.git", &hosts[..1]), None, "GitHub não conectado");
        assert_eq!(remote_project("git@gitlab.empresa.com.br:projeto.git", &hosts), None, "sem grupo");
        assert_eq!(remote_project("C:/repos/local", &hosts), None);
    }

    #[test]
    fn roots_are_unique_and_without_trailing_slash() {
        let roots = ["C:\\Repos\\".to_string(), "c:\\repos".to_string(), " ".to_string(), "D:/trabalho/".to_string()];
        assert_eq!(normalize_roots(&roots), ["C:\\Repos", "D:/trabalho"]);
    }

    #[test]
    fn reads_the_last_repositories_block_of_the_plan() {
        let plan = "Plano\n\n```repositories\n[{\"project\": \"velho/a\", \"branch\": \"x\"}]\n```\n\nRevisto:\n```repositories\n\
            [{\"project\": \" /grupo/sistema/caixa.git \", \"branch\": \"feature/CLOUD-1\", \"base\": \"develop\"},\n\
             {\"project\": \"grupo/sistema/CAIXA\", \"branch\": \"outra\"}, {\"project\": \"grupo/sistema/api\", \"branch\": \"b\", \"base\": \" \"}]\n```\n";
        let repositories = parse_planned_repositories(plan).unwrap().unwrap();
        assert_eq!(
            repositories,
            [
                PlannedRepository { project: "grupo/sistema/caixa".into(), host: None, branch: "feature/CLOUD-1".into(), base: Some("develop".into()) },
                PlannedRepository { project: "grupo/sistema/api".into(), host: None, branch: "b".into(), base: None },
            ]
        );
        let single = parse_planned_repositories("```repositories\n{\"project\": \"g/p\", \"branch\": \"b\"}\n```").unwrap().unwrap();
        assert_eq!(single.len(), 1, "objeto só vale como lista de um");
        assert!(parse_planned_repositories("sem bloco\n```json\n[]\n```").is_none());
        assert!(parse_planned_repositories("```repositories\n[{\"project\": \"g/p\"}]\n```").unwrap().is_err(), "sem branch");
        assert!(parse_planned_repositories("```repositories\nnão é json\n```").unwrap().is_err());
    }

    #[test]
    fn branch_names_follow_the_git_rules() {
        for valid in ["feature/CLOUD-30320", "fix/CLOUD-1-ajuste-tela", "develop", "release/1.2"] {
            assert_eq!(validate_branch_name(valid), Ok(()), "{valid}");
        }
        for invalid in ["", "com espaço", "a..b", "-x", "x/", "x.", "a//b", "x.lock", "a/.oculta", "a:b", "a~1", "@", "a@{1}"] {
            assert!(validate_branch_name(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn a_continued_repository_keeps_the_branch_and_reopens_the_copy() {
        let repository = RunRepository {
            project: "g/p".into(),
            code_host: IntegrationKind::Gitlab,
            branch: "b".into(),
            base_branch: None,
            local_path: Some("C:/repos/p".into()),
            needs_clone: false,
            work_copy: Some("C:/repos/.orquestra/p-1".into()),
            copy_state: WorkCopyState::KeptWithChanges,
        };
        let continued = repository.continued();
        assert_eq!((continued.branch.as_str(), continued.copy_state, continued.work_copy.as_deref()), ("b", WorkCopyState::Pending, None));
        assert_eq!(continued.check_ready(), Ok(()));
        let without_folder = RunRepository { local_path: None, ..repository.clone() };
        assert!(without_folder.check_ready().unwrap_err().contains("não há pasta raiz"));
        let bad_branch = RunRepository { branch: "a b".into(), ..repository };
        assert!(bad_branch.check_ready().unwrap_err().starts_with("A branch \"a b\" do projeto g/p tem espaço"));
        let in_english = with_locale(Locale::En, || (bad_branch.check_ready().unwrap_err(), without_folder.check_ready().unwrap_err()));
        assert!(in_english.0.starts_with("The branch \"a b\" of project g/p has a space"), "{}", in_english.0);
        assert!(in_english.1.contains("no root folder"), "{}", in_english.1);
        assert_eq!(clone_folder("C:/repos", "grupo/sistema/caixa"), Path::new("C:/repos/caixa"));
        assert_eq!(ssh_clone_url("gitlab.x.com", "grupo/sistema/caixa"), "git@gitlab.x.com:grupo/sistema/caixa.git");
    }

    #[test]
    fn work_copy_folder_sits_next_to_the_repository() {
        assert_eq!(work_copy_folder("C:/repos/caixa", "3f9e2a1b-77aa-4c"), Path::new("C:/repos/.orquestra/caixa-3f9e2a1b"));
    }
}
