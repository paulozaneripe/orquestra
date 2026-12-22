//! Base comum dos provedores que rodam as CLIs oficiais (Claude Code e Codex), logadas com a assinatura do usuário:
//! achar o executável, guardar a situação da conta e os modelos, montar o pedido de uma chamada e rodar o processo com
//! o pedido pelo stdin, lendo a saída linha a linha e encerrando na hora quando a resposta é cancelada.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::RwLock;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::application::ports::{AgentWorkspace, Binary, CancelSignal, ContentBlock, PromptMessage, SignIn, HOOK_SUBCOMMAND};
use crate::domain::conversation::Role;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::provider::{ModelInfo, ProviderAccount, ProviderInfo, ProviderStatus};

/// Comandos curtos (situação do login, lista de modelos): passou disso, a CLI travou.
const QUICK_COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
/// Login no navegador: o tempo de a pessoa entrar com a conta (antes disso ela pode cancelar).
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Pasta das chamadas, dentro da pasta temporária e fora de qualquer projeto (nenhum CLAUDE.md ou AGENTS.md de projeto
/// é lido).
const RUNS_FOLDER: &str = "orquestra-cli";
/// Abre a transcrição quando o pedido leva o histórico: as CLIs recebem uma mensagem por chamada.
const HISTORY_INTRO_PT_BR: &str =
    "Esta é a conversa até agora, da mensagem mais antiga para a mais recente. Responda à última mensagem do usuário, como o assistente.\n";
const HISTORY_INTRO_EN: &str =
    "This is the conversation so far, from the oldest message to the most recent. Reply to the user's last message, as the assistant.\n";

fn history_intro() -> &'static str {
    tr(HISTORY_INTRO_PT_BR, HISTORY_INTRO_EN)
}

/// Marcas da transcrição no idioma em uso: a etiqueta da mensagem, os autores e as chamadas de ferramenta.
struct TranscriptLabels {
    message: &'static str,
    author: &'static str,
    user: &'static str,
    assistant: &'static str,
    tool_call: &'static str,
    tool_error: &'static str,
    tool_result: &'static str,
}

fn transcript_labels() -> TranscriptLabels {
    match locale() {
        Locale::PtBr => TranscriptLabels {
            message: "mensagem",
            author: "autor",
            user: "usuário",
            assistant: "assistente",
            tool_call: "chamada da ferramenta",
            tool_error: "erro da ferramenta",
            tool_result: "resultado da ferramenta",
        },
        Locale::En => TranscriptLabels {
            message: "message",
            author: "author",
            user: "user",
            assistant: "assistant",
            tool_call: "tool call",
            tool_error: "tool error",
            tool_result: "tool result",
        },
    }
}

/// Eventos de hook que as duas CLIs mandam ao Orquestra: antes de cada ferramenta própria (a decisão) e depois dela (o
/// fim; no Codex, com sucesso ou falha).
pub const HOOK_EVENTS: [&str; 2] = ["PreToolUse", "PostToolUse"];

/// Fim de uma ferramenta que falhou, que só o Claude Code separa do `PostToolUse`. Não vai para o Codex: desde a 0.179 ele
/// recusa a configuração com um evento que não conhece ("unknown configuration field `hooks.PostToolUseFailure`").
pub const CLAUDE_FAILURE_HOOK_EVENT: &str = "PostToolUseFailure";

/// O executável do núcleo e os argumentos que o fazem rodar como hook (`orquestra-core hook <url>`). As CLIs passam ao
/// hook o próprio ambiente, com o token da resposta.
pub fn hook_invocation(hook_url: &str) -> Result<(String, String), String> {
    let program = std::env::current_exe()
        .map_err(|e| format!("{}: {e}", tr("Não foi possível localizar o núcleo para o hook", "Could not locate the core for the hook")))?;
    Ok((program.display().to_string().replace('\\', "/"), format!("{HOOK_SUBCOMMAND} {hook_url}")))
}

/// Uma CLI oficial: o nome no PATH e os locais onde os instaladores a colocam quando ela fica fora do PATH.
pub struct CliProgram {
    /// Nome para as mensagens ("Claude Code").
    pub name: &'static str,
    /// Comando no PATH ("claude").
    pub command: &'static str,
    /// Locais conhecidos fora do PATH: (variável de ambiente da pasta base, caminho relativo).
    pub known_locations: &'static [(&'static str, &'static str)],
}

impl CliProgram {
    /// Primeiro executável que existir: o PATH (`.exe` e, de instalações pelo npm, `.cmd`) e depois os locais conhecidos.
    pub fn find(&self) -> Option<PathBuf> {
        let extensions: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
        let path_dirs = std::env::var_os("PATH").map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>()).unwrap_or_default();
        let in_path = path_dirs.into_iter().flat_map(|dir| extensions.iter().map(move |ext| dir.join(format!("{}{ext}", self.command))));
        let known = self
            .known_locations
            .iter()
            .filter_map(|(variable, relative)| std::env::var_os(variable).map(|base| PathBuf::from(base).join(relative)));
        in_path.chain(known).find(|path| path.is_file())
    }
}

/// Variáveis de ambiente de uma CLI (ex.: a pasta própria do Codex).
pub type CliEnv<'a> = &'a [(&'a str, &'a OsStr)];

/// O que falta para a conta ficar pronta. Guarda o motivo, não o texto: o aviso é escrito na hora de ler, no idioma em
/// uso (a conta só é conferida de novo ao abrir o app ou em "Testar conexão").
#[derive(Debug, Clone)]
pub enum AccountIssue {
    /// O executável não está nesta máquina.
    NotInstalled,
    /// Instalado, sem login: cada CLI diz com qual conta entrar, no idioma em uso.
    SignIn(fn() -> &'static str),
    /// A verificação não rodou; a mensagem é a do processo.
    CheckFailed(String),
}

impl AccountIssue {
    fn describe(&self, cli: &CliProgram) -> String {
        match self {
            Self::NotInstalled => match locale() {
                Locale::PtBr => format!("{} não foi encontrado nesta máquina. Instale e faça login.", cli.name),
                Locale::En => format!("{} was not found on this machine. Install it and sign in.", cli.name),
            },
            Self::SignIn(hint) => hint().to_owned(),
            Self::CheckFailed(message) => message.clone(),
        }
    }
}

/// Situação da conta na CLI.
#[derive(Debug, Clone)]
pub struct CliAccount {
    pub program: Option<PathBuf>,
    pub status: ProviderStatus,
    /// O que falta quando a conta não está pronta (instalar, fazer login); pronta, nada.
    pub issue: Option<AccountIssue>,
    /// Quem está logado, quando a CLI informa.
    pub identity: Option<ProviderAccount>,
}

impl CliAccount {
    pub fn ready(program: PathBuf) -> Self {
        Self { program: Some(program), status: ProviderStatus::Ready, issue: None, identity: None }
    }

    /// Pronta, com quem está logado (o que a CLI não informar fica de fora).
    pub fn ready_as(program: PathBuf, identity: ProviderAccount) -> Self {
        let known = identity.email.is_some() || identity.plan.is_some();
        Self { identity: known.then_some(identity), ..Self::ready(program) }
    }

    /// Instalado, falta entrar com a conta; `hint` escreve o aviso no idioma em uso.
    pub fn needs_sign_in(program: PathBuf, hint: fn() -> &'static str) -> Self {
        Self { program: Some(program), status: ProviderStatus::NeedsConfiguration, issue: Some(AccountIssue::SignIn(hint)), identity: None }
    }

    /// A verificação do login falhou com esta mensagem.
    pub fn check_failed(program: PathBuf, message: impl Into<String>) -> Self {
        let issue = Some(AccountIssue::CheckFailed(message.into()));
        Self { program: Some(program), status: ProviderStatus::NeedsConfiguration, issue, identity: None }
    }

    fn not_installed() -> Self {
        Self { program: None, status: ProviderStatus::NeedsConfiguration, issue: Some(AccountIssue::NotInstalled), identity: None }
    }
}

/// Estado de um provedor de CLI: identidade, conta e modelos. A conta é lida na abertura do app e a cada "Testar conexão".
pub struct CliProviderState {
    pub cli: &'static CliProgram,
    id: &'static str,
    name: &'static str,
    vendor: &'static str,
    account: RwLock<CliAccount>,
    models: RwLock<Vec<ModelInfo>>,
}

impl CliProviderState {
    /// Antes da primeira verificação vale só a presença do executável: com ele a conta é tida como pronta (se o login
    /// tiver caído, a resposta mostra o erro da própria CLI).
    pub fn new(cli: &'static CliProgram, id: &'static str, name: &'static str, vendor: &'static str, models: Vec<ModelInfo>) -> Self {
        let account = match cli.find() {
            Some(program) => CliAccount::ready(program),
            None => CliAccount::not_installed(),
        };
        Self { cli, id, name, vendor, account: RwLock::new(account), models: RwLock::new(models) }
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn info(&self) -> ProviderInfo {
        let account = self.account.read().unwrap().clone();
        ProviderInfo {
            id: self.id.into(),
            name: self.name.into(),
            vendor: self.vendor.into(),
            status: account.status,
            status_detail: account.issue.map(|issue| issue.describe(self.cli)),
            account: account.identity.filter(|_| account.status == ProviderStatus::Ready),
            requires_account: true,
            models: self.models.read().unwrap().clone(),
        }
    }

    pub fn models(&self) -> Vec<ModelInfo> {
        self.models.read().unwrap().clone()
    }

    /// Troca a lista pelos modelos lidos da CLI; uma lista vazia mantém a atual.
    pub fn replace_models(&self, models: Vec<ModelInfo>) {
        if !models.is_empty() {
            *self.models.write().unwrap() = models;
        }
    }

    /// Procura o executável de novo (pode ter sido instalado com o app aberto) e confere o login com `check`, que recebe
    /// o executável e devolve a conta ou o que falta.
    pub async fn verify<F, Fut>(&self, check: F) -> CliAccount
    where
        F: FnOnce(PathBuf) -> Fut,
        Fut: std::future::Future<Output = CliAccount>,
    {
        let account = match self.cli.find() {
            Some(program) => check(program).await,
            None => CliAccount::not_installed(),
        };
        *self.account.write().unwrap() = account.clone();
        account
    }

    /// Executável instalado (para o login), ou o aviso de que falta instalar.
    pub fn installed_program(&self) -> Result<PathBuf, String> {
        self.cli.find().ok_or_else(|| AccountIssue::NotInstalled.describe(self.cli))
    }

    /// Executável para responder, ou o motivo de não poder.
    pub fn usable_program(&self) -> Result<PathBuf, String> {
        let account = self.account.read().unwrap().clone();
        match (account.status, account.program) {
            (ProviderStatus::Ready, Some(program)) => Ok(program),
            _ => Err(match account.issue {
                Some(issue) => issue.describe(self.cli),
                None => match locale() {
                    Locale::PtBr => format!("{} não está pronto.", self.cli.name),
                    Locale::En => format!("{} is not ready.", self.cli.name),
                },
            }),
        }
    }
}

/// Parte do pedido de uma chamada, já na ordem: textos seguidos viram um só.
#[derive(Debug, Clone, PartialEq)]
pub enum PromptPart {
    Text(String),
    Image { media_type: String, data: Binary },
    Document { name: String, media_type: String, data: Binary },
}

/// Monta a mensagem única que vai à CLI. Uma mensagem só do usuário vai como está; com histórico, a conversa vira uma
/// transcrição marcada por autor, com os anexos no lugar em que apareceram.
pub fn prompt_parts(messages: &[PromptMessage]) -> Vec<PromptPart> {
    let single_user_message = matches!(messages, [only] if only.role == Role::User);
    let mut parts = PromptParts::default();
    let labels = transcript_labels();
    if !single_user_message {
        parts.text(history_intro());
    }
    for message in messages {
        let author = match message.role {
            Role::User => labels.user,
            Role::Assistant => labels.assistant,
        };
        if !single_user_message {
            parts.text(&format!("\n<{} {}=\"{author}\">\n", labels.message, labels.author));
        }
        for block in &message.content {
            match block {
                ContentBlock::Text(text) => parts.text(text),
                ContentBlock::Image { media_type, data } => parts.0.push(PromptPart::Image { media_type: media_type.clone(), data: data.clone() }),
                ContentBlock::Document { name, media_type, data } => {
                    parts.0.push(PromptPart::Document { name: name.clone(), media_type: media_type.clone(), data: data.clone() })
                }
                ContentBlock::ToolCall { name, input, .. } => parts.text(&format!("\n[{} {name}: {input}]\n", labels.tool_call)),
                ContentBlock::ToolResult { output, is_error, .. } => {
                    let label = if *is_error { labels.tool_error } else { labels.tool_result };
                    parts.text(&format!("\n[{label}: {output}]\n"))
                }
            }
        }
        if !single_user_message {
            parts.text(&format!("\n</{}>\n", labels.message));
        }
    }
    parts.0
}

#[derive(Default)]
struct PromptParts(Vec<PromptPart>);

impl PromptParts {
    fn text(&mut self, text: &str) {
        match self.0.last_mut() {
            Some(PromptPart::Text(last)) => last.push_str(text),
            _ => self.0.push(PromptPart::Text(text.to_string())),
        }
    }
}

/// Saída de um comando curto.
pub struct QuickOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Roda um comando curto (sem entrada) numa pasta neutra e devolve a saída inteira.
pub async fn run_quick(program: &Path, args: &[&str], env: CliEnv<'_>) -> Result<QuickOutput, String> {
    run_command(program, args, env, QUICK_COMMAND_TIMEOUT).await
}

/// Login da CLI (abre o navegador) até a pessoa concluir, o tempo acabar ou o `cancel`: cancelado, o processo do login é
/// encerrado (o `kill_on_drop` age quando a espera é abandonada) e libera, por exemplo, a porta local do Codex.
pub async fn sign_in(cli: &CliProgram, program: &Path, args: &[&str], env: CliEnv<'_>, cancel: &CancelSignal) -> Result<SignIn, String> {
    tokio::select! {
        output = run_command(program, args, env, SIGN_IN_TIMEOUT) => {
            let output = output?;
            if output.success { Ok(SignIn::Completed) } else { Err(exit_error(cli, &format!("{}\n{}", output.stdout, output.stderr))) }
        }
        _ = cancel.cancelled() => Ok(SignIn::Cancelled),
    }
}

/// Roda um comando sem entrada até `timeout` e devolve a saída inteira.
pub async fn run_command(program: &Path, args: &[&str], env: CliEnv<'_>, timeout: Duration) -> Result<QuickOutput, String> {
    let mut command = base_command(program, env);
    command.args(args).current_dir(neutral_dir()?).stdin(Stdio::null());
    let output = tokio::time::timeout(timeout, command.output())
        .await
        .map_err(|_| match locale() {
            Locale::PtBr => format!("{} não respondeu a tempo.", program_name(program)),
            Locale::En => format!("{} did not respond in time.", program_name(program)),
        })?
        .map_err(|e| match locale() {
            Locale::PtBr => format!("Não foi possível executar {}: {e}", program.display()),
            Locale::En => format!("Could not run {}: {e}", program.display()),
        })?;
    Ok(QuickOutput {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Parar não espera mais que isso pelo encerramento dos comandos da CLI.
#[cfg(windows)]
const END_TREE_TIMEOUT: Duration = Duration::from_secs(5);

/// Como terminou uma chamada em streaming.
pub enum RunEnd {
    /// O processo terminou; o stderr explica o erro quando a saída não trouxe o resultado.
    Exited { stderr: String },
    Cancelled,
}

/// Roda a CLI na pasta de trabalho com `input` no stdin e entrega cada linha da saída a `on_line`, até o processo
/// terminar ou o cancelamento (que encerra na hora o processo e os comandos que ele abriu).
pub async fn run_streaming(
    program: &Path,
    args: &[String],
    env: CliEnv<'_>,
    working_dir: &Path,
    input: Vec<u8>,
    cancel: &CancelSignal,
    mut on_line: impl FnMut(&str) + Send,
) -> Result<RunEnd, String> {
    let mut command = base_command(program, env);
    command.args(args).current_dir(working_dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| match locale() {
        Locale::PtBr => format!("Não foi possível iniciar {}: {e}", program.display()),
        Locale::En => format!("Could not start {}: {e}", program.display()),
    })?;

    // Entrada, saída e erros ao mesmo tempo: um pedido grande não trava esperando a CLI ler, nem a CLI trava com o
    // stderr cheio. Ao soltar o stdin, a CLI sabe que o pedido acabou.
    let mut stdin = child.stdin.take().ok_or(tr("A CLI ficou sem entrada padrão.", "The CLI has no standard input."))?;
    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(&input).await;
    });
    let mut stderr = child.stderr.take().ok_or(tr("A CLI ficou sem saída de erro.", "The CLI has no error output."))?;
    let error_reader = tokio::spawn(async move {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text).await;
        text
    });
    let stdout = child.stdout.take().ok_or(tr("A CLI ficou sem saída padrão.", "The CLI has no standard output."))?;
    let mut lines = BufReader::new(stdout).lines();
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) if line.trim().is_empty() => {}
                Ok(Some(line)) => on_line(&line),
                Ok(None) => break,
                Err(e) => {
                    return Err(match locale() {
                        Locale::PtBr => format!("Falha ao ler a resposta de {}: {e}", program_name(program)),
                        Locale::En => format!("Failed to read the response from {}: {e}", program_name(program)),
                    })
                }
            },
            _ = cancel.cancelled() => {
                end_process_tree(&child).await;
                let _ = child.kill().await;
                writer.abort();
                error_reader.abort();
                return Ok(RunEnd::Cancelled);
            }
        }
    }
    child.wait().await.map_err(|e| match locale() {
        Locale::PtBr => format!("Falha ao esperar {}: {e}", program_name(program)),
        Locale::En => format!("Failed to wait for {}: {e}", program_name(program)),
    })?;
    writer.abort();
    let stderr = error_reader.await.unwrap_or_default();
    Ok(RunEnd::Exited { stderr })
}

/// Encerra os comandos que a CLI abriu (builds, testes, servidores MCP) junto com ela. No Windows, encerrar um processo não
/// encerra os filhos dele: parado o agente, um build seguia rodando e prendia os arquivos da cópia de trabalho.
#[cfg(windows)]
async fn end_process_tree(child: &tokio::process::Child) {
    let Some(pid) = child.id() else { return };
    let mut command = Command::new("taskkill");
    command.args(["/T", "/F", "/PID", &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.creation_flags(CREATE_NO_WINDOW);
    let _ = tokio::time::timeout(END_TREE_TIMEOUT, command.status()).await;
}

#[cfg(not(windows))]
async fn end_process_tree(_child: &tokio::process::Child) {}

/// Ambiente do agente para a CLI (perfil git do Orquestra).
pub fn workspace_env(workspace: &AgentWorkspace) -> impl Iterator<Item = (&str, &OsStr)> {
    workspace.env.iter().map(|(name, value)| (name.as_str(), OsStr::new(value)))
}

/// Onde a CLI roda: a cópia isolada do repositório ou, sem ela, a pasta vazia da chamada.
pub fn working_dir(workspace: &AgentWorkspace, run: &RunFolder) -> PathBuf {
    workspace.folder.clone().unwrap_or_else(|| run.working_dir())
}

/// Pasta de uma chamada, apagada no fim: os arquivos que a CLI recebe (instruções, imagens) e a pasta de trabalho vazia
/// onde ela roda.
pub struct RunFolder(PathBuf);

impl RunFolder {
    pub fn create() -> Result<Self, String> {
        let folder = std::env::temp_dir().join(RUNS_FOLDER).join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(folder.join("trabalho"))
            .map_err(|e| format!("{}: {e}", tr("Não foi possível criar a pasta da chamada", "Could not create the call folder")))?;
        Ok(Self(folder))
    }

    pub fn working_dir(&self) -> PathBuf {
        self.0.join("trabalho")
    }

    pub fn write(&self, name: &str, content: &[u8]) -> Result<PathBuf, String> {
        let path = self.0.join(name);
        std::fs::write(&path, content)
            .map_err(|e| format!("{}: {e}", tr("Não foi possível preparar o arquivo da chamada", "Could not prepare the call file")))?;
        Ok(path)
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Última linha não vazia (a mensagem de erro das CLIs costuma estar no fim do stderr).
pub fn last_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).last()
}

/// Mensagem de quando a CLI terminou com erro sem explicar na saída padrão.
pub fn exit_error(cli: &CliProgram, stderr: &str) -> String {
    match last_line(stderr) {
        Some(line) => match locale() {
            Locale::PtBr => format!("{} terminou com erro: {line}", cli.name),
            Locale::En => format!("{} ended with an error: {line}", cli.name),
        },
        None => match locale() {
            Locale::PtBr => format!("{} terminou com erro sem dizer o motivo.", cli.name),
            Locale::En => format!("{} ended with an error without saying why.", cli.name),
        },
    }
}

fn base_command(program: &Path, env: CliEnv<'_>) -> Command {
    let mut command = Command::new(program);
    command.kill_on_drop(true);
    for (name, value) in env {
        command.env(name, value);
    }
    // Sem janela de console piscando a cada resposta.
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

fn neutral_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(RUNS_FOLDER);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("{}: {e}", tr("Não foi possível criar a pasta das CLIs", "Could not create the CLIs folder")))?;
    Ok(dir)
}

fn program_name(program: &Path) -> String {
    program.file_stem().map_or_else(|| program.display().to_string(), |stem| stem.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::domain::locale::with_locale;

    use super::*;

    static MISSING: CliProgram = CliProgram { name: "Ferramenta X", command: "ferramenta-que-nao-existe-orquestra", known_locations: &[] };

    #[cfg(windows)]
    #[tokio::test]
    async fn stopping_also_ends_the_commands_the_cli_started() {
        let folder = std::env::temp_dir().join(format!("orquestra-parar-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        // A "CLI" abre outro programa, que segura a pasta dele enquanto roda (como um build na cópia de trabalho).
        let args = ["/C", "ping -n 60 127.0.0.1"].map(String::from);
        let cancel = CancelSignal::default();
        let started = std::time::Instant::now();
        // Só para depois de o segundo programa escrever: ele já está rodando.
        let stop = |line: &str| if line.contains("127.0.0.1") { cancel.cancel() };
        let end = run_streaming(Path::new("cmd"), &args, &[], &folder, Vec::new(), &cancel, stop).await;
        assert!(matches!(end, Ok(RunEnd::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(10));
        let mut is_free = false;
        for _ in 0..20 {
            is_free = std::fs::remove_dir(&folder).is_ok();
            if is_free {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(is_free, "o programa aberto pela CLI ainda roda na pasta");
    }

    #[test]
    fn last_line_skips_blank_lines() {
        assert_eq!(last_line("aviso\nerro final\n\n"), Some("erro final"));
        assert_eq!(last_line("  \n"), None);
    }

    #[test]
    fn missing_program_is_reported_as_not_installed() {
        let state = CliProviderState::new(&MISSING, "x", "X", "X", Vec::new());
        let info = state.info();
        assert_eq!(info.status, ProviderStatus::NeedsConfiguration);
        assert!(info.requires_account);
        assert!(state.usable_program().unwrap_err().contains("Ferramenta X não foi encontrado"));
    }

    #[test]
    fn the_account_notice_follows_the_language_in_use() {
        // Conferida em português e lida depois da troca: o aviso sai no idioma novo, sem conferir a conta de novo.
        let state = CliProviderState::new(&MISSING, "x", "X", "X", Vec::new());
        let hint = || tr("Entre com a conta X.", "Sign in with X.");
        *state.account.write().unwrap() = CliAccount::needs_sign_in(PathBuf::from("x.exe"), hint);
        assert_eq!(state.info().status_detail.as_deref(), Some("Entre com a conta X."));
        with_locale(Locale::En, || {
            assert_eq!(state.info().status_detail.as_deref(), Some("Sign in with X."));
            assert!(state.usable_program().unwrap_err().contains("Sign in with X."));
            *state.account.write().unwrap() = CliAccount::not_installed();
            assert!(state.info().status_detail.unwrap().contains("Ferramenta X was not found"));
        });
    }

    #[test]
    fn a_single_user_message_goes_as_it_is() {
        let parts = prompt_parts(&[PromptMessage::text(Role::User, "oi")]);
        assert_eq!(parts, [PromptPart::Text("oi".into())]);
    }

    #[test]
    fn history_becomes_a_transcript_with_attachments_in_place() {
        let png = Binary(Arc::from(&b"png"[..]));
        let messages = [
            PromptMessage {
                role: Role::User,
                content: vec![ContentBlock::Image { media_type: "image/png".into(), data: png.clone() }, ContentBlock::Text("o que é?".into())],
            },
            PromptMessage::text(Role::Assistant, "Um quadrado."),
            PromptMessage::text(Role::User, "de que cor?"),
        ];
        let parts = prompt_parts(&messages);
        assert_eq!(parts.len(), 3, "texto, imagem e o resto do texto");
        assert_eq!(parts[0], PromptPart::Text(format!("{HISTORY_INTRO_PT_BR}\n<mensagem autor=\"usuário\">\n")));
        assert_eq!(parts[1], PromptPart::Image { media_type: "image/png".into(), data: png });
        let PromptPart::Text(rest) = &parts[2] else { panic!("texto esperado") };
        assert_eq!(
            rest,
            "o que é?\n</mensagem>\n\n<mensagem autor=\"assistente\">\nUm quadrado.\n</mensagem>\n\n<mensagem autor=\"usuário\">\nde que cor?\n</mensagem>\n"
        );
    }

    #[test]
    fn transcript_and_errors_follow_the_english_language() {
        crate::domain::locale::with_locale(Locale::En, || {
            let messages = [PromptMessage::text(Role::Assistant, "A square."), PromptMessage::text(Role::User, "what color?")];
            let parts = prompt_parts(&messages);
            let [PromptPart::Text(text)] = parts.as_slice() else { panic!("texto esperado") };
            let transcript = "\n<message author=\"assistant\">\nA square.\n</message>\n\n<message author=\"user\">\nwhat color?\n</message>\n";
            assert_eq!(text, &format!("{HISTORY_INTRO_EN}{transcript}"));
            assert_eq!(exit_error(&MISSING, ""), "Ferramenta X ended with an error without saying why.");
        });
    }
}
