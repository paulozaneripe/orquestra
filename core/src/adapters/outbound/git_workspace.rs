//! Repositórios locais e cópias isoladas (git worktree), pelo git da máquina. A varredura só olha nomes de pastas e o
//! remote de cada repositório; as cópias são criadas e removidas pelo próprio git, que mantém a branch no repositório.
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command;

use crate::application::ports::{ChangesTarget, DiffRange, FoundRepository, RepositoryScan, RepositoryWorkspace, WorkCopyRequest};
use crate::domain::changes::{
    parse_commit_log, parse_unified_diff, uncommitted_paths, untracked_file, untracked_paths, BranchCommit, ChangedFile, COMMIT_LOG_FORMAT, MAX_UNTRACKED_BYTES,
};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::repository::{has_git, WorkCopyClose, WORK_COPIES_FOLDER};
use crate::domain::wsl::WslPath;

/// Nome de uma cópia que já saiu e está sendo apagada em segundo plano, ao lado das outras.
const DISCARDED_COPY_PREFIX: &str = ".apagando-";
/// Tirar a cópia do lugar é instantâneo; um processo que acabou de ser encerrado ainda prende os arquivos por um momento.
const DISCARD_ATTEMPTS: u32 = 4;
const DISCARD_RETRY_WAIT: Duration = Duration::from_millis(250);
/// Uma cópia pequena termina de sair neste tempo; uma grande (`node_modules`, `target`) segue saindo sem segurar a conversa.
const DELETION_WAIT: Duration = Duration::from_millis(500);

/// Até onde a varredura desce a partir de cada pasta raiz (`raiz/grupo/sistema/repositorio` = 3).
const MAX_DEPTH: usize = 4;
/// Pastas que nunca têm repositórios de projeto e podem ser enormes.
const SKIPPED_FOLDERS: &[&str] = &["node_modules", "target", "dist", "build", "vendor", "bin", "obj", "out"];
const QUICK_TIMEOUT: Duration = Duration::from_secs(15);
/// Buscar as branches do remote e montar a cópia (checkout de todos os arquivos) pode demorar em repositórios grandes.
const NETWORK_TIMEOUT: Duration = Duration::from_secs(180);
/// Clonar baixa o histórico inteiro do projeto.
const CLONE_TIMEOUT: Duration = Duration::from_secs(900);
/// Buscar só a branch base, ao ler as alterações: a aba espera por ela, então uma rede lenta não segura a leitura por muito tempo.
const BASE_FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// Diff e status de uma cópia com muitos arquivos alterados.
const DIFF_TIMEOUT: Duration = Duration::from_secs(60);
/// Esperas entre as tentativas do fetch: o SSH do GitLab às vezes recusa uma conexão e aceita a seguinte (11/12, cópia
/// do Publicador que não abriu numa tentativa e abriu na outra).
const FETCH_RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(5)];
/// Linhas que o git acrescenta a toda falha de conexão com o remote: não dizem a causa, que vem antes delas.
const GENERIC_REMOTE_ERROR_LINES: [&str; 3] =
    ["fatal: Could not read from remote repository.", "Please make sure you have the correct access rights", "and the repository exists."];
const MAX_ERROR_DETAIL_CHARS: usize = 400;

pub struct GitRepositoryWorkspace;

/// Cliente SSH dos agentes e do teste da configuração. No Windows, o OpenSSH do sistema: o do Git Bash é recusado
/// pelo GitLab com a mesma chave (testado em 10/12).
pub fn ssh_program() -> String {
    #[cfg(windows)]
    {
        let system_root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let openssh = system_root.join("System32").join("OpenSSH").join("ssh.exe");
        if openssh.is_file() {
            return openssh.display().to_string();
        }
    }
    "ssh".to_string()
}

/// Roda o git sem abrir janela, com tempo limite. Erro = a última linha do que o git disse.
async fn git(directory: &Path, args: &[&str], env: &[(String, String)], timeout: Duration) -> Result<String, String> {
    git_output(directory, args, env, timeout).await.map(|stdout| String::from_utf8_lossy(&stdout).trim().to_string())
}

/// A saída do git como veio (sem aparar): um diff precisa dos espaços do começo e do fim das linhas.
async fn git_output(directory: &Path, args: &[&str], env: &[(String, String)], timeout: Duration) -> Result<Vec<u8>, String> {
    let wsl = WslPath::parse(&directory.to_string_lossy());
    let mut command = if let Some(location) = &wsl {
        // WSL recebe argumentos separados, sem shell. SSH, GPG e perfil pertencem à distribuição.
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["--distribution", &location.distro, "--cd", &location.linux, "--exec", "git"]);
        cmd.env("GIT_TERMINAL_PROMPT", "0").env("WSLENV", "GIT_TERMINAL_PROMPT/u");
        for arg in args {
            if let Some(path) = WslPath::parse(arg) {
                if !path.distro.eq_ignore_ascii_case(&location.distro) {
                    return Err(tr("O repositório e a cópia precisam estar na mesma distribuição WSL.", "Repository and copy must share a WSL distribution.").into());
                }
                cmd.arg(path.linux);
            } else {
                cmd.arg(arg);
            }
        }
        cmd
    } else {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(directory).args(args);
        cmd.envs(env.iter().map(|(name, value)| (name, value)));
        cmd
    };
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = match tokio::time::timeout(timeout, command.output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => return Err(format!("{}: {error}", tr("não foi possível executar o git", "could not run git"))),
        Err(_) => {
            let (seconds, command) = (timeout.as_secs(), args.join(" "));
            return Err(match locale() {
                Locale::PtBr => format!("o git demorou mais de {seconds} s em '{command}'"),
                Locale::En => format!("git took longer than {seconds} s on '{command}'"),
            });
        }
    };
    if output.status.success() {
        return Ok(output.stdout);
    }
    let context = wsl.map(|p| format!("WSL ({}): ", p.distro)).unwrap_or_default();
    let stderr = if output.stderr.is_empty() && !context.is_empty() { &output.stdout } else { &output.stderr };
    let detail = if stderr.get(1) == Some(&0) {
        String::from_utf16_lossy(&stderr.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(stderr).into_owned()
    };
    let mut command = args;
    while let ["-c", _, rest @ ..] = command {
        command = rest;
    }
    Err(format!("{context}git {}: {}", command.first().unwrap_or(&""), error_detail(&detail)))
}

/// O que o git disse da falha: a última linha, salvo numa falha de conexão com o remote, em que as últimas são o aviso
/// genérico de acesso e a causa (a recusa do SSH, um limite do servidor...) vem antes.
fn error_detail(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if lines.iter().any(|line| line.starts_with("usage: git diff --no-index")) {
        return tr("A pasta da comparação não é mais um repositório Git.", "The comparison folder is no longer a Git repository.").into();
    }
    let specific: Vec<&str> = lines.iter().copied().filter(|line| !GENERIC_REMOTE_ERROR_LINES.contains(line)).collect();
    let detail = match (specific.is_empty(), lines.len() == specific.len()) {
        (true, _) => lines.last().map_or_else(|| tr("sem detalhes", "no details").to_string(), |line| line.to_string()),
        (false, true) => specific.iter().find(|line| line.starts_with("fatal:") || line.starts_with("error:"))
            .copied().unwrap_or_else(|| if specific.iter().any(|line| line.starts_with("usage:")) { specific[0] } else { specific[specific.len() - 1] }).to_string(),
        (false, false) => {
            format!("{} ({})", specific.join(" / "), tr("sem acesso ao repositório no GitLab", "no access to the repository on GitLab"))
        }
    };
    match detail.char_indices().nth(MAX_ERROR_DETAIL_CHARS) {
        Some((cut, _)) => format!("{}...", &detail[..cut]),
        None => detail,
    }
}

/// Atualiza as branches do remote, tentando de novo quando a conexão falha.
async fn fetch_origin(repository: &Path, env: &[(String, String)]) -> Result<(), String> {
    let mut delays = FETCH_RETRY_DELAYS.iter();
    loop {
        match git(repository, &["fetch", "--prune", "origin"], env, NETWORK_TIMEOUT).await {
            Ok(_) => return Ok(()),
            Err(error) => match delays.next() {
                Some(delay) => tokio::time::sleep(*delay).await,
                None => return Err(error),
            },
        }
    }
}

/// Repositórios dentro das pastas raiz: pastas com uma pasta `.git` (um `.git` arquivo é uma cópia isolada ou um
/// submódulo, que não contam). Não desce dentro de um repositório.
fn find_repository_folders(roots: &[String]) -> (Vec<PathBuf>, Vec<String>) {
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for root in roots {
        let root_path = PathBuf::from(root);
        if !root_path.is_dir() {
            missing.push(root.clone());
            continue;
        }
        let mut pending = vec![(root_path, 0)];
        while let Some((folder, depth)) = pending.pop() {
            if folder.join(".git").is_dir() {
                found.push(folder);
                continue;
            }
            if depth == MAX_DEPTH {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                if is_folder && !name.starts_with('.') && !SKIPPED_FOLDERS.contains(&name.as_str()) {
                    pending.push((entry.path(), depth + 1));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    (found, missing)
}

async fn has_ref(repository: &Path, reference: &str) -> bool {
    git(repository, &["rev-parse", "--verify", "--quiet", reference], &[], QUICK_TIMEOUT).await.is_ok()
}

/// Ponto de partida de uma branch nova: a branch pedida (no remote, se existir lá) ou a principal do remote.
async fn base_of_new_branch(repository: &Path, base_branch: Option<&str>) -> String {
    if let Some(base) = base_branch {
        let remote = format!("origin/{base}");
        return if has_ref(repository, &format!("refs/remotes/{remote}")).await { remote } else { base.to_string() };
    }
    git(repository, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"], &[], QUICK_TIMEOUT).await.unwrap_or_else(|_| "HEAD".into())
}

#[async_trait]
impl RepositoryWorkspace for GitRepositoryWorkspace {
    fn ssh_program(&self) -> String {
        ssh_program()
    }

    async fn scan(&self, roots: &[String]) -> RepositoryScan {
        let roots = roots.to_vec();
        let (folders, missing_roots) = tokio::task::spawn_blocking(move || find_repository_folders(&roots)).await.unwrap_or_default();
        let mut repositories = Vec::with_capacity(folders.len());
        for folder in folders {
            let remote_url = git(&folder, &["config", "--get", "remote.origin.url"], &[], QUICK_TIMEOUT).await.ok().filter(|url| !url.is_empty());
            repositories.push(FoundRepository { path: folder.display().to_string(), remote_url });
        }
        RepositoryScan { repositories, missing_roots }
    }

    async fn find_work_copy(&self, repository: &str, branch: &str) -> Option<PathBuf> {
        let listing = git(Path::new(repository), &["worktree", "list", "--porcelain"], &[], QUICK_TIMEOUT).await.ok()?;
        work_copy_of_branch(&listing, branch, repository)
    }

    async fn clone_repository(&self, url: &str, folder: &Path, env: &[(String, String)]) -> Result<(), String> {
        if folder.exists() {
            return Err(match locale() {
                Locale::PtBr => format!("A pasta {} já existe: o projeto não foi clonado", folder.display()),
                Locale::En => format!("Folder {} already exists: the project was not cloned", folder.display()),
            });
        }
        let parent = folder
            .parent()
            .ok_or_else(|| format!("{}: {}", tr("Pasta inválida para o clone", "Invalid folder for the clone"), folder.display()))?;
        std::fs::create_dir_all(parent).map_err(|e| match locale() {
            Locale::PtBr => format!("Não foi possível criar a pasta {}: {e}", parent.display()),
            Locale::En => format!("Could not create folder {}: {e}", parent.display()),
        })?;
        git(parent, &["clone", url, &folder.display().to_string()], env, CLONE_TIMEOUT).await.map(|_| ()).map_err(|error| match locale() {
            Locale::PtBr => format!("O projeto não foi clonado de {url} ({error})"),
            Locale::En => format!("The project was not cloned from {url} ({error})"),
        })
    }

    async fn open_work_copy(&self, request: WorkCopyRequest<'_>) -> Result<(), String> {
        let repository = Path::new(request.repository);
        let branch = request.branch;
        git(repository, &["check-ref-format", "--branch", branch], &[], QUICK_TIMEOUT)
            .await
            .map_err(|_| match locale() {
                Locale::PtBr => format!("'{branch}' não é um nome de branch válido"),
                Locale::En => format!("'{branch}' is not a valid branch name"),
            })?;
        if git(repository, &["remote"], &[], QUICK_TIMEOUT).await?.lines().any(|remote| remote == "origin") {
            fetch_origin(repository, request.env).await.map_err(|error| {
                let failure = tr("Não foi possível atualizar o repositório pelo GitLab", "Could not update the repository from GitLab");
                format!("{failure} ({error})")
            })?;
        }
        if let Some(parent) = request.folder.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("{}: {e}", tr("Não foi possível criar a pasta das cópias", "Could not create the copies folder")))?;
        }
        // O git não abre a mesma branch em duas pastas: se ela está aberta em outra (em geral a do usuário, depois de um
        // checkout), o motivo vai claro em vez do erro do `git worktree`. Entradas de pastas apagadas saem antes.
        let _ = git(repository, &["worktree", "prune"], &[], QUICK_TIMEOUT).await;
        let listing = git(repository, &["worktree", "list", "--porcelain"], &[], QUICK_TIMEOUT).await.unwrap_or_default();
        if let Some(open_in) = folder_with_branch(&listing, branch, request.repository) {
            return Err(branch_open_elsewhere(branch, &open_in));
        }
        let folder = request.folder.display().to_string();
        let args: Vec<String> = if has_ref(repository, &format!("refs/heads/{branch}")).await {
            vec!["worktree".into(), "add".into(), folder, branch.into()]
        } else if has_ref(repository, &format!("refs/remotes/origin/{branch}")).await {
            vec!["worktree".into(), "add".into(), "-b".into(), branch.into(), folder, format!("origin/{branch}")]
        } else {
            let base = base_of_new_branch(repository, request.base_branch).await;
            vec!["worktree".into(), "add".into(), "--no-track".into(), "-b".into(), branch.into(), folder, base]
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        git(repository, &args, request.env, NETWORK_TIMEOUT)
            .await
            .map(|_| ())
            .map_err(|error| format!("{} ({error})", tr("A cópia isolada não foi criada", "The isolated copy was not created")))
    }

    async fn close_work_copy(&self, repository: &str, folder: &Path, env: &[(String, String)]) -> Result<WorkCopyClose, String> {
        if !folder.exists() {
            return Ok(WorkCopyClose::Removed);
        }
        let repository = Path::new(repository);
        if has_git(folder) {
            let changes = git(folder, &["status", "--porcelain"], env, NETWORK_TIMEOUT).await?;
            if !changes.is_empty() {
                return Ok(WorkCopyClose::KeptWithChanges);
            }
            if let Some(copies) = discard_folder(folder).await {
                let _ = git(repository, &["worktree", "prune"], env, QUICK_TIMEOUT).await;
                delete_discarded(copies).await;
                return Ok(WorkCopyClose::Removed);
            }
            // Algum processo ainda prende a pasta: o git tira o que der, e o resto sai quando nada mais a prender.
            let path = folder.display().to_string();
            let removed = git(repository, &["worktree", "remove", path.as_str()], env, NETWORK_TIMEOUT).await;
            let _ = git(repository, &["worktree", "prune"], env, QUICK_TIMEOUT).await;
            // No Windows, um processo com a pasta aberta (build, terminal, Explorer) impede o git de apagar a pasta depois de
            // ele já ter tirado os arquivos e o registro da cópia: sem o `.git`, a cópia saiu, e só a pasta ficou para trás.
            if let Err(error) = removed {
                if has_git(folder) {
                    return Err(error);
                }
            }
        }
        // Sobra de uma remoção que não terminou (às vezes vazia): sai agora, se nada mais a prender.
        let _ = git(repository, &["worktree", "prune"], env, QUICK_TIMEOUT).await;
        let _ = std::fs::remove_dir_all(folder);
        // A pasta `.orquestra` sai junto quando fica vazia (só apaga pasta vazia).
        if let Some(copies) = folder.parent() {
            let _ = std::fs::remove_dir(copies);
        }
        Ok(WorkCopyClose::Removed)
    }

    async fn fetch_base(&self, folder: &Path, base_branch: &str, env: &[(String, String)]) -> Result<(), String> {
        let refspec = format!("+refs/heads/{base_branch}:refs/remotes/origin/{base_branch}");
        git(folder, &["fetch", "--no-tags", "origin", refspec.as_str()], env, BASE_FETCH_TIMEOUT).await.map(|_| ())
    }

    async fn changes(&self, folder: &Path, base_branch: Option<&str>, target: ChangesTarget<'_>, range: DiffRange<'_>) -> Result<Vec<ChangedFile>, String> {
        let since = match range.from {
            Some(commit) => commit.to_string(),
            None => branch_start(folder, base_branch, target).await,
        };
        let mut args = vec!["-c", "core.quotepath=false", "-c", "core.longpaths=true", "diff", "-M", "--no-color", "--no-ext-diff", since.as_str()];
        // Até um commit, a ponta da branch (sem a cópia) ou, sem nada, a pasta da cópia como está.
        match (range.to, target) {
            (Some(commit), _) => args.push(commit),
            (None, ChangesTarget::Branch(branch)) => args.push(branch),
            (None, ChangesTarget::WorkingTree) => {}
        }
        let diff = git_output(folder, &args, &[], DIFF_TIMEOUT).await?;
        let mut files = parse_unified_diff(&String::from_utf8_lossy(&diff));
        // O que falta commitar só entra quando o diff vai até a versão atual da cópia.
        if target == ChangesTarget::WorkingTree && range.to.is_none() {
            let status = git_output(
                folder,
                &["-c", "core.quotepath=false", "status", "--porcelain=v1", "-z", "--untracked-files=all"],
                &[],
                DIFF_TIMEOUT,
            )
            .await?;
            let status = String::from_utf8_lossy(&status);
            let uncommitted = uncommitted_paths(&status);
            for file in &mut files {
                file.uncommitted = uncommitted.contains(&file.path);
            }
            for path in untracked_paths(&status) {
                files.push(untracked_file(path.clone(), read_small_file(&folder.join(&path)).as_deref()));
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    async fn has_branch(&self, folder: &Path, branch: &str) -> bool {
        has_ref(folder, &format!("refs/heads/{branch}")).await
    }

    async fn commits(&self, folder: &Path, base_branch: Option<&str>, target: ChangesTarget<'_>) -> Result<Vec<BranchCommit>, String> {
        let since = branch_start(folder, base_branch, target).await;
        let range = format!("{since}..{}", branch_tip(target));
        let log = git_output(folder, &["-c", "i18n.logOutputEncoding=UTF-8", "log", COMMIT_LOG_FORMAT, &range], &[], QUICK_TIMEOUT).await?;
        Ok(parse_commit_log(&String::from_utf8_lossy(&log)))
    }
}

/// Ponta da branch da aba: o HEAD da cópia ou a branch no repositório local.
fn branch_tip<'a>(target: ChangesTarget<'a>) -> &'a str {
    match target {
        ChangesTarget::WorkingTree => "HEAD",
        ChangesTarget::Branch(branch) => branch,
    }
}

/// Onde a branch saiu da base: o que entrou na base depois não é desta tarefa.
async fn branch_start(folder: &Path, base_branch: Option<&str>, target: ChangesTarget<'_>) -> String {
    let base = base_of_new_branch(folder, base_branch).await;
    git(folder, &["merge-base", &base, branch_tip(target)], &[], QUICK_TIMEOUT).await.unwrap_or(base)
}

/// Conteúdo de um arquivo novo para o diff, se couber em `MAX_UNTRACKED_BYTES`.
fn read_small_file(path: &Path) -> Option<Vec<u8>> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_UNTRACKED_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

/// Na listagem `git worktree list --porcelain`, a cópia isolada (em `.orquestra`) que está na branch. A branch aberta na
/// pasta do usuário não conta: ali os agentes não trabalham.
/// Pasta (do usuário ou uma cópia) em que a branch está aberta, pela listagem `git worktree list --porcelain`.
fn folder_with_branch(listing: &str, branch: &str, repository: &str) -> Option<PathBuf> {
    let checked_out = format!("branch refs/heads/{branch}");
    listing.split("\n\n").find_map(|entry| {
        let folder = entry.lines().find_map(|line| line.strip_prefix("worktree "))?;
        if !entry.lines().any(|line| line == checked_out) { return None; }
        match WslPath::parse(repository) {
            Some(wsl) => wsl.unc(folder),
            None => Some(PathBuf::from(folder)),
        }
    })
}

fn branch_open_elsewhere(branch: &str, folder: &Path) -> String {
    let folder = folder.display();
    match locale() {
        Locale::PtBr => format!(
            "a branch {branch} está aberta na pasta {folder}, e o git não abre a mesma branch em duas pastas. Troque a branch \
             dessa pasta (por exemplo, git switch develop) e envie de novo: os agentes trabalham numa cópia separada para \
             não mexer no que você tem aberto."
        ),
        Locale::En => format!(
            "branch {branch} is checked out in folder {folder}, and git does not open the same branch in two folders. Switch \
             that folder to another branch (for example, git switch develop) and send again: the agents work in a separate \
             copy so they don't touch what you have open."
        ),
    }
}

/// Tira a cópia do lugar trocando o nome dela, o que não depende do tamanho; devolve a pasta das cópias. Nulo: não deu.
async fn discard_folder(folder: &Path) -> Option<PathBuf> {
    let copies = folder.parent()?.to_path_buf();
    let discarded = copies.join(format!("{DISCARDED_COPY_PREFIX}{}", uuid::Uuid::new_v4()));
    for attempt in 1..=DISCARD_ATTEMPTS {
        if std::fs::rename(folder, &discarded).is_ok() {
            return Some(copies);
        }
        if attempt < DISCARD_ATTEMPTS {
            tokio::time::sleep(DISCARD_RETRY_WAIT).await;
        }
    }
    None
}

/// Apaga em segundo plano as cópias tiradas do lugar, também as que sobraram de um app fechado no meio, e a pasta das
/// cópias, se ficou vazia.
async fn delete_discarded(copies: PathBuf) {
    let deletion = tokio::task::spawn_blocking(move || {
        for entry in std::fs::read_dir(&copies).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(DISCARDED_COPY_PREFIX) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        let _ = std::fs::remove_dir(&copies);
    });
    let _ = tokio::time::timeout(DELETION_WAIT, deletion).await;
}

fn work_copy_of_branch(listing: &str, branch: &str, repository: &str) -> Option<PathBuf> {
    let folder = folder_with_branch(listing, branch, repository)?;
    let in_copies = folder.parent().and_then(Path::file_name).is_some_and(|name| name == WORK_COPIES_FOLDER);
    (in_copies && folder.is_dir()).then_some(folder)
}

#[cfg(test)]
mod tests {
    #[test]
    fn errors_show_the_cause_instead_of_the_generic_access_warning() {
        assert!(error_detail("warning: Not a git repository.\nusage: git diff --no-index [<options>] <path> <path>\n--output <file> output to a specific file").contains("repositório Git"));
        let refused = "Connection closed by 10.0.0.1 port 22\r\nfatal: Could not read from remote repository.\n\nPlease make sure you have the correct access rights\nand the repository exists.\n";
        assert_eq!(error_detail(refused), "Connection closed by 10.0.0.1 port 22 (sem acesso ao repositório no GitLab)");
        assert_eq!(error_detail("warning: x\nfatal: invalid reference: main\n"), "fatal: invalid reference: main");
        assert_eq!(error_detail("and the repository exists.\n"), "and the repository exists.");
        assert_eq!(error_detail(""), "sem detalhes");
        assert_eq!(error_detail("fatal: detected dubious ownership\n\ngit config --global --add safe.directory x"), "fatal: detected dubious ownership");
        let refused_in_english = crate::domain::locale::with_locale(Locale::En, || error_detail(refused));
        assert_eq!(refused_in_english, "Connection closed by 10.0.0.1 port 22 (no access to the repository on GitLab)");
        assert!(error_detail(&"á".repeat(500)).ends_with("..."));
    }

    use super::*;

    /// Identidade sem assinatura, como o perfil do Orquestra a passa ao git (por cima do `~/.gitconfig`).
    fn identity(name: &str, email: &str) -> Vec<(String, String)> {
        [("GIT_CONFIG_COUNT", "4"), ("GIT_CONFIG_KEY_0", "user.name"), ("GIT_CONFIG_VALUE_0", name)]
            .into_iter()
            .chain([("GIT_CONFIG_KEY_1", "user.email"), ("GIT_CONFIG_VALUE_1", email)])
            .chain([("GIT_CONFIG_KEY_2", "commit.gpgsign"), ("GIT_CONFIG_VALUE_2", "false")])
            .chain([("GIT_CONFIG_KEY_3", "core.longpaths"), ("GIT_CONFIG_VALUE_3", "true")])
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    /// Repositório de teste com um remote local (bare), um commit na `main` e uma branch `antiga` só no remote.
    async fn sample_repository(base: &Path) -> PathBuf {
        let identity = identity("Teste", "teste@x.com");
        let remote = base.join("remoto.git");
        let repository = base.join("raiz").join("grupo").join("app");
        std::fs::create_dir_all(&repository).unwrap();
        git(base, &["init", "--bare", "-b", "main", &remote.display().to_string()], &[], QUICK_TIMEOUT).await.unwrap();
        git(&repository, &["init", "-b", "main"], &[], QUICK_TIMEOUT).await.unwrap();
        std::fs::write(repository.join("leia.md"), "oi\n").unwrap();
        for args in [
            vec!["add", "."],
            vec!["commit", "-m", "inicio"],
            vec!["remote", "add", "origin", &remote.display().to_string()],
            vec!["push", "-u", "origin", "main"],
            vec!["push", "origin", "main:antiga"],
            vec!["remote", "set-head", "origin", "main"],
        ] {
            git(&repository, &args, &identity, QUICK_TIMEOUT).await.unwrap();
        }
        repository
    }

    #[tokio::test]
    #[cfg(windows)]
    #[ignore = "Requer WSL com Git e ORQUESTRA_TEST_DISTRO"]
    async fn native_wsl_worktree_roundtrip() {
        let distro = std::env::var("ORQUESTRA_TEST_DISTRO").unwrap();
        let base = PathBuf::from(format!(r"\\wsl.localhost\{distro}\tmp\orquestra teste ação {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&base).unwrap();
        let remote = base.join("remote.git");
        let repo = base.join("app");
        let workspace = GitRepositoryWorkspace;
        git(&base, &["init", "--bare", "-b", "main", "remote.git"], &[], QUICK_TIMEOUT).await.unwrap();
        workspace.clone_repository(remote.to_str().unwrap(), &repo, &[]).await.unwrap();
        for (key, value) in [("user.name","Teste"),("user.email","teste@example.invalid"),("commit.gpgsign","false")] {
            git(&repo, &["config", "--local", key, value], &[], QUICK_TIMEOUT).await.unwrap();
        }
        git(&repo, &["commit","--allow-empty","-m","início"], &[], QUICK_TIMEOUT).await.unwrap();
        git(&repo, &["push","origin","main"], &[], QUICK_TIMEOUT).await.unwrap();
        let folder = base.join(WORK_COPIES_FOLDER).join("app-1");
        let repository = repo.to_str().unwrap();
        let branch = "feat/teste";
        workspace.open_work_copy(WorkCopyRequest { repository, folder: &folder, branch, base_branch: Some("main"), env: &[] }).await.unwrap();
        assert_eq!(workspace.find_work_copy(repository, branch).await.as_ref(), Some(&folder));
        std::fs::write(folder.join("ação.txt"), "teste").unwrap();
        assert_eq!(workspace.close_work_copy(repository, &folder, &[]).await, Ok(WorkCopyClose::KeptWithChanges));
        git(&folder, &["add","."], &[], QUICK_TIMEOUT).await.unwrap();
        git(&folder, &["commit","-m","ação"], &[], QUICK_TIMEOUT).await.unwrap();
        git(&folder, &["push","origin",branch], &[], QUICK_TIMEOUT).await.unwrap();
        assert!(has_ref(&remote, "refs/heads/feat/teste").await);
        assert_eq!(workspace.close_work_copy(repository, &folder, &[]).await, Ok(WorkCopyClose::Removed));
        assert!(!folder.exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn finds_repositories_and_works_in_an_isolated_copy() {
        let base = std::env::temp_dir().join(format!("orquestra-copias-{}", uuid::Uuid::new_v4()));
        let repository = sample_repository(&base).await;
        std::fs::create_dir_all(base.join("raiz").join("node_modules").join("pacote").join(".git")).unwrap();
        let workspace = GitRepositoryWorkspace;

        let roots = [base.join("raiz").display().to_string(), base.join("nao-existe").display().to_string()];
        let scan = workspace.scan(&roots).await;
        assert_eq!(scan.repositories.len(), 1, "node_modules fica de fora: {scan:?}");
        assert_eq!(scan.repositories[0].path, repository.display().to_string());
        assert!(scan.repositories[0].remote_url.as_deref().is_some_and(|url| url.ends_with("remoto.git")));
        assert_eq!(scan.missing_roots, [roots[1].clone()]);

        // Branch nova a partir da principal do remote; o perfil do Orquestra assina o commit feito na cópia.
        let folder = base.join(WORK_COPIES_FOLDER).join("app-1");
        let profile = identity("Orquestra", "agente@x.com");
        let request = |branch, folder| WorkCopyRequest { repository: repository.to_str().unwrap(), folder, branch, base_branch: None, env: &profile };
        workspace.open_work_copy(request("feature/CLOUD-1", &folder)).await.unwrap();
        assert_eq!(git(&folder, &["branch", "--show-current"], &[], QUICK_TIMEOUT).await.unwrap(), "feature/CLOUD-1");
        std::fs::write(folder.join("novo.txt"), "x\n").unwrap();
        assert_eq!(workspace.close_work_copy(repository.to_str().unwrap(), &folder, &profile).await, Ok(WorkCopyClose::KeptWithChanges));
        // A cópia mantida é achada pela branch (a próxima execução a reaproveita); a branch da pasta do usuário não conta.
        let kept = workspace.find_work_copy(repository.to_str().unwrap(), "feature/CLOUD-1").await.unwrap();
        assert_eq!(kept.canonicalize().unwrap(), folder.canonicalize().unwrap());
        assert_eq!(workspace.find_work_copy(repository.to_str().unwrap(), "main").await, None);
        git(&folder, &["add", "."], &profile, QUICK_TIMEOUT).await.unwrap();
        git(&folder, &["commit", "-m", "agente"], &profile, QUICK_TIMEOUT).await.unwrap();
        assert_eq!(git(&folder, &["log", "-1", "--format=%an <%ae>"], &[], QUICK_TIMEOUT).await.unwrap(), "Orquestra <agente@x.com>");
        assert_eq!(workspace.close_work_copy(repository.to_str().unwrap(), &folder, &profile).await, Ok(WorkCopyClose::Removed));
        assert!(!folder.exists() && !folder.parent().unwrap().exists(), "a cópia sai, e a pasta das cópias vazia também");
        assert!(has_ref(&repository, "refs/heads/feature/CLOUD-1").await, "a branch fica");

        // Com arquivos ignorados pelo git (node_modules), a cópia sai do lugar na hora e o que ela tinha sai em seguida, junto
        // com o que sobrou de um app fechado no meio.
        let heavy = base.join(WORK_COPIES_FOLDER).join("app-pesada");
        workspace.open_work_copy(request("feature/CLOUD-1", &heavy)).await.unwrap();
        std::fs::write(repository.join(".git").join("info").join("exclude"), "node_modules\n").unwrap();
        std::fs::create_dir_all(heavy.join("node_modules").join("pacote")).unwrap();
        std::fs::write(heavy.join("node_modules").join("pacote").join("index.js"), "x").unwrap();
        let abandoned = base.join(WORK_COPIES_FOLDER).join(format!("{DISCARDED_COPY_PREFIX}antiga"));
        std::fs::create_dir_all(abandoned.join("node_modules")).unwrap();
        assert_eq!(workspace.close_work_copy(repository.to_str().unwrap(), &heavy, &profile).await, Ok(WorkCopyClose::Removed));
        assert!(!heavy.exists());
        for _ in 0..50 {
            if !abandoned.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!abandoned.exists(), "as sobras saem junto");
        assert_eq!(workspace.find_work_copy(repository.to_str().unwrap(), "feature/CLOUD-1").await, None, "a branch fica livre");

        // Remoção que não terminou: o git já tirou a cópia, mas a pasta ficou (vazia ou com sobras presas no Windows).
        let leftover = base.join(WORK_COPIES_FOLDER).join("app-sobra");
        std::fs::create_dir_all(leftover.join("target")).unwrap();
        assert_eq!(workspace.close_work_copy(repository.to_str().unwrap(), &leftover, &profile).await, Ok(WorkCopyClose::Removed));
        assert!(!leftover.exists(), "a sobra sai no fechamento");

        // A branch que já existe (no repositório ou só no remote) é usada em vez de criada.
        let again = base.join("copias").join("app-2");
        workspace.open_work_copy(request("feature/CLOUD-1", &again)).await.unwrap();
        assert_eq!(git(&again, &["log", "-1", "--format=%s"], &[], QUICK_TIMEOUT).await.unwrap(), "agente");
        let remote_only = base.join("copias").join("app-3");
        workspace.open_work_copy(request("antiga", &remote_only)).await.unwrap();
        assert_eq!(git(&remote_only, &["branch", "--show-current"], &[], QUICK_TIMEOUT).await.unwrap(), "antiga");

        let invalid_folder = base.join("copias").join("x");
        let invalid = workspace.open_work_copy(request("nome inválido..", &invalid_folder)).await;
        assert!(invalid.unwrap_err().contains("não é um nome de branch válido"));

        // A branch aberta na pasta do usuário: o motivo claro, com a pasta, em vez do erro do git.
        git(&repository, &["switch", "-c", "feature/CLOUD-9"], &profile, QUICK_TIMEOUT).await.unwrap();
        let busy_folder = base.join("copias").join("app-4");
        let busy = workspace.open_work_copy(request("feature/CLOUD-9", &busy_folder)).await.unwrap_err();
        assert!(busy.starts_with("a branch feature/CLOUD-9 está aberta na pasta ") && busy.contains("Troque a branch"), "{busy}");
        assert!(!busy_folder.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Contra um repositório real do GitLab (fetch pelo SSH): `ORQUESTRA_REAL_REPO=<pasta> ORQUESTRA_REAL_KEY=<chave privada>
    /// cargo test real_gitlab -- --ignored`. A branch de teste fica só no repositório local indicado.
    #[tokio::test]
    #[ignore]
    async fn real_gitlab_repository_opens_and_closes_a_copy() {
        let repository = std::env::var("ORQUESTRA_REAL_REPO").expect("ORQUESTRA_REAL_REPO");
        let key = std::env::var("ORQUESTRA_REAL_KEY").expect("ORQUESTRA_REAL_KEY").replace('\\', "/");
        let mut env = identity("Orquestra", "agente@x.com");
        env.push(("GIT_SSH_COMMAND".into(), format!("\"{}\" -i \"{key}\" -o IdentitiesOnly=yes -o BatchMode=yes", ssh_program().replace('\\', "/"))));
        let folder = crate::domain::repository::work_copy_folder(&repository, &uuid::Uuid::new_v4().to_string());
        let started = std::time::Instant::now();
        let request = WorkCopyRequest { repository: &repository, folder: &folder, branch: "orquestra/teste-copia", base_branch: None, env: &env };
        GitRepositoryWorkspace.open_work_copy(request).await.unwrap();
        eprintln!("cópia aberta em {:?}: {}", started.elapsed(), folder.display());
        assert!(folder.join("package.json").is_file() || folder.read_dir().unwrap().count() > 1);
        assert_eq!(GitRepositoryWorkspace.close_work_copy(&repository, &folder, &env).await, Ok(WorkCopyClose::Removed));
        git(Path::new(&repository), &["branch", "-D", "orquestra/teste-copia"], &[], QUICK_TIMEOUT).await.unwrap();
    }

    #[tokio::test]
    async fn after_fetching_the_base_a_merged_branch_shows_only_what_is_not_committed() {
        let base = std::env::temp_dir().join(format!("orquestra-mergeado-{}", uuid::Uuid::new_v4()));
        let repository = sample_repository(&base).await;
        let workspace = GitRepositoryWorkspace;
        let profile = identity("Orquestra", "agente@x.com");
        let folder = base.join(WORK_COPIES_FOLDER).join("app-1");
        let repository = repository.to_str().unwrap();
        let request = WorkCopyRequest { repository, folder: &folder, branch: "feature/CLOUD-1", base_branch: Some("main"), env: &profile };
        workspace.open_work_copy(request).await.unwrap();
        std::fs::write(folder.join("leia.md"), "oi\ntchau\n").unwrap();
        git(&folder, &["commit", "-am", "tchau"], &profile, QUICK_TIMEOUT).await.unwrap();
        git(&folder, &["push", "origin", "feature/CLOUD-1"], &profile, QUICK_TIMEOUT).await.unwrap();

        // O MR é mergeado no remote, por outra pasta; na cópia fica uma alteração que ninguém commitou.
        let other = base.join("outra");
        git(&base, &["clone", base.join("remoto.git").to_str().unwrap(), other.to_str().unwrap()], &profile, QUICK_TIMEOUT).await.unwrap();
        git(&other, &["merge", "--no-ff", "-m", "Merge do MR", "origin/feature/CLOUD-1"], &profile, QUICK_TIMEOUT).await.unwrap();
        git(&other, &["push", "origin", "main"], &profile, QUICK_TIMEOUT).await.unwrap();
        std::fs::write(folder.join("novo.txt"), "a\n").unwrap();

        let paths = |files: Vec<ChangedFile>| files.into_iter().map(|f| f.path).collect::<Vec<_>>();
        let before = workspace.changes(&folder, Some("main"), ChangesTarget::WorkingTree, DiffRange::default()).await.unwrap();
        assert_eq!(paths(before), ["leia.md", "novo.txt"], "com a base da última busca, a branch inteira");
        workspace.fetch_base(&folder, "main", &profile).await.unwrap();
        let after = workspace.changes(&folder, Some("main"), ChangesTarget::WorkingTree, DiffRange::default()).await.unwrap();
        assert_eq!(paths(after), ["novo.txt"], "com a base nova, só o que falta commitar");
        assert!(workspace.commits(&folder, Some("main"), ChangesTarget::WorkingTree).await.unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn changes_compare_with_the_base_and_mark_what_is_not_committed() {
        let base = std::env::temp_dir().join(format!("orquestra-diff-{}", uuid::Uuid::new_v4()));
        let repository = sample_repository(&base).await;
        let workspace = GitRepositoryWorkspace;
        let profile = identity("Orquestra", "agente@x.com");
        let folder = base.join(WORK_COPIES_FOLDER).join("app-1");
        let request = WorkCopyRequest { repository: repository.to_str().unwrap(), folder: &folder, branch: "feature/CLOUD-1", base_branch: Some("main"), env: &profile };
        workspace.open_work_copy(request).await.unwrap();

        // Um commit na branch, uma alteração sem commit e um arquivo novo fora do git (com acento no nome).
        std::fs::write(folder.join("leia.md"), "oi\ntchau\n").unwrap();
        git(&folder, &["commit", "-am", "tchau"], &profile, QUICK_TIMEOUT).await.unwrap();
        std::fs::write(folder.join("leia.md"), "olá\ntchau\n").unwrap();
        std::fs::write(folder.join("ação.txt"), "a\nb\n").unwrap();

        let files = workspace.changes(&folder, Some("main"), ChangesTarget::WorkingTree, DiffRange::default()).await.unwrap();
        let summary: Vec<(&str, u32, u32, bool)> = files.iter().map(|f| (f.path.as_str(), f.additions, f.deletions, f.uncommitted)).collect();
        assert_eq!(summary, [("ação.txt", 2, 0, true), ("leia.md", 2, 1, true)]);
        assert!(files[1].patch.contains("-oi\n+olá\n+tchau"), "{}", files[1].patch);

        // Sem a cópia, a branch no repositório local: só o commit.
        let files = workspace.changes(&repository, Some("main"), ChangesTarget::Branch("feature/CLOUD-1"), DiffRange::default()).await.unwrap();
        let summary: Vec<(&str, u32, u32, bool)> = files.iter().map(|f| (f.path.as_str(), f.additions, f.deletions, f.uncommitted)).collect();
        assert_eq!(summary, [("leia.md", 1, 0, false)]);

        // Um segundo commit: a lista traz os dois, do mais novo ao mais antigo, e o diff de um commit só traz o dele.
        std::fs::write(folder.join("ação.txt"), "a\nb\n").unwrap();
        git(&folder, &["add", "ação.txt"], &profile, QUICK_TIMEOUT).await.unwrap();
        git(&folder, &["commit", "-m", "Ação nova"], &profile, QUICK_TIMEOUT).await.unwrap();
        let commits = workspace.commits(&folder, Some("main"), ChangesTarget::WorkingTree).await.unwrap();
        let subjects: Vec<&str> = commits.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["Ação nova", "tchau"]);
        let only_first = DiffRange { from: None, to: Some(&commits[1].hash) };
        let files = workspace.changes(&folder, Some("main"), ChangesTarget::WorkingTree, only_first).await.unwrap();
        let summary: Vec<(&str, u32, bool)> = files.iter().map(|f| (f.path.as_str(), f.additions, f.uncommitted)).collect();
        assert_eq!(summary, [("leia.md", 1, false)], "até um commit, nada do que falta commitar");
        let only_second = DiffRange { from: Some(&commits[1].hash), to: Some(&commits[0].hash) };
        let files = workspace.changes(&folder, Some("main"), ChangesTarget::WorkingTree, only_second).await.unwrap();
        assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["ação.txt"]);
        let since_second = DiffRange { from: Some(&commits[1].hash), to: None };
        let files = workspace.changes(&folder, Some("main"), ChangesTarget::WorkingTree, since_second).await.unwrap();
        let summary: Vec<(&str, bool)> = files.iter().map(|f| (f.path.as_str(), f.uncommitted)).collect();
        assert_eq!(summary, [("ação.txt", false), ("leia.md", true)], "do commit até a cópia, com o que falta commitar");
        let _ = std::fs::remove_dir_all(&base);
    }
}
