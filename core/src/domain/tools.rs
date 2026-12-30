//! Ferramentas que os agentes usam: as do servidor MCP do Orquestra (GitLab, YouTrack e os servidores personalizados) e as
//! das próprias CLIs (arquivos, terminal, git). Aqui fica o que cada chamada faz e o que o modo de permissão da conversa decide sobre ela.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::effort::PermissionMode;
use crate::domain::locale::tr;
use crate::domain::setup::IntegrationKind;

/// O que a chamada faz. Serializado para a interface e gravado nas escolhas dos servidores personalizados: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolAccess {
    /// Só consulta: nada muda (serviço, arquivo ou repositório).
    Read,
    /// Publica algo no serviço, que outras pessoas veem: cria, altera ou apaga (comentário, tarefa, apontamento...).
    Write,
    /// Cria ou altera arquivos na pasta de trabalho.
    Edit,
    /// Roda um comando no terminal que pode alterar algo (instalar, testar, commit, push...).
    Command,
}

impl ToolAccess {
    pub const ALL: [ToolAccess; 4] = [ToolAccess::Read, ToolAccess::Write, ToolAccess::Edit, ToolAccess::Command];

    /// Chave gravada no histórico: a mesma que a interface recebe (não renomear).
    pub fn key(self) -> &'static str {
        match self {
            ToolAccess::Read => "read",
            ToolAccess::Write => "write",
            ToolAccess::Edit => "edit",
            ToolAccess::Command => "command",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|access| access.key() == key)
    }

    /// Ferramenta de um serviço que não diz o que cada uma faz: vale a classificação que o adaptador conhece. Uma
    /// ferramenta nova (ou renomeada) do serviço conta como escrita até ser classificada, e por isso pede aprovação.
    pub fn known_or_write(known: Option<ToolAccess>) -> Self {
        known.unwrap_or(ToolAccess::Write)
    }
}

/// Grupo da ferramenta: como a tela agrupa as chamadas (e, depois, o que cada agente pode usar). Serializado para a
/// interface: não renomear (as chaves das integrações são as mesmas de `IntegrationKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolFamily {
    Files,
    Terminal,
    Git,
    Gitlab,
    Github,
    Youtrack,
    /// O Chrome do usuário, pela extensão Claude in Chrome (Testador com Claude).
    Browser,
    /// Um servidor MCP personalizado (o nome dele vai em `ToolActivity::source`).
    Mcp,
    /// O próprio Orquestra: agentes, filas e servidores MCP criados pelo chat livre.
    Orquestra,
}

impl ToolFamily {
    pub const ALL: [ToolFamily; 9] = [
        ToolFamily::Files,
        ToolFamily::Terminal,
        ToolFamily::Git,
        ToolFamily::Gitlab,
        ToolFamily::Github,
        ToolFamily::Youtrack,
        ToolFamily::Browser,
        ToolFamily::Mcp,
        ToolFamily::Orquestra,
    ];

    /// Chave gravada no histórico: a mesma que a interface recebe (não renomear).
    pub fn key(self) -> &'static str {
        match self {
            ToolFamily::Files => "files",
            ToolFamily::Terminal => "terminal",
            ToolFamily::Git => "git",
            ToolFamily::Gitlab => "gitlab",
            ToolFamily::Github => "github",
            ToolFamily::Youtrack => "youtrack",
            ToolFamily::Browser => "browser",
            ToolFamily::Mcp => "mcp",
            ToolFamily::Orquestra => "orquestra",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.key() == key)
    }
}

impl From<IntegrationKind> for ToolFamily {
    fn from(kind: IntegrationKind) -> Self {
        match kind {
            IntegrationKind::Gitlab => ToolFamily::Gitlab,
            IntegrationKind::Github => ToolFamily::Github,
            IntegrationKind::Youtrack => ToolFamily::Youtrack,
        }
    }
}

/// Andamento de uma chamada de ferramenta, ligada à resposta do agente que a fez. Vai à tela a cada passo e fica no
/// histórico da conversa (a última situação de cada chamada).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolActivity {
    pub conversation_id: String,
    pub message_id: String,
    /// Identifica a chamada (e a aprovação dela, em `tools.resolveApproval`).
    pub call_id: String,
    pub family: ToolFamily,
    /// Servidor MCP personalizado que respondeu (o nome no momento da chamada); nas demais famílias, nada.
    pub source: Option<String>,
    /// Nome da ferramenta no serviço (sem o prefixo) ou na CLI (`Bash`, `Edit`, `apply_patch`...).
    pub tool: String,
    pub access: ToolAccess,
    pub status: ToolCallStatus,
    /// Argumentos da chamada, para o usuário ver o que vai acontecer antes de aprovar.
    pub arguments: Value,
    /// O que a chamada faz, já pronto para ler: o comando, o arquivo e o diff. As ferramentas dos serviços não têm.
    pub preview: Option<ToolPreview>,
    /// Motivo de uma recusa ou falha.
    pub detail: Option<String>,
}

/// Resumo de uma chamada das CLIs para a tela: uma linha e, quando há, o conteúdo (comando inteiro ou diff).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPreview {
    /// Linha curta: o comando, o arquivo ou o padrão buscado.
    pub summary: String,
    pub content: Option<String>,
    pub format: PreviewFormat,
}

/// Como a tela mostra o conteúdo. Valores serializados são contrato com a interface e chaves do histórico: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewFormat {
    Command,
    Diff,
    Text,
}

impl PreviewFormat {
    pub const ALL: [PreviewFormat; 3] = [PreviewFormat::Command, PreviewFormat::Diff, PreviewFormat::Text];

    pub fn key(self) -> &'static str {
        match self {
            PreviewFormat::Command => "command",
            PreviewFormat::Diff => "diff",
            PreviewFormat::Text => "text",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.key() == key)
    }
}

/// Valores serializados são contrato com a interface e chaves do histórico: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolCallStatus {
    AwaitingApproval,
    Running,
    Done,
    Failed,
    Denied,
}

impl ToolCallStatus {
    pub const ALL: [ToolCallStatus; 5] =
        [ToolCallStatus::AwaitingApproval, ToolCallStatus::Running, ToolCallStatus::Done, ToolCallStatus::Failed, ToolCallStatus::Denied];

    pub fn key(self) -> &'static str {
        match self {
            ToolCallStatus::AwaitingApproval => "awaitingApproval",
            ToolCallStatus::Running => "running",
            ToolCallStatus::Done => "done",
            ToolCallStatus::Failed => "failed",
            ToolCallStatus::Denied => "denied",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.key() == key)
    }
}

/// O app fechou com a chamada esperando aprovação: a resposta acabou junto, e a chamada não rodou. Use
/// `interrupted_approval()`, no idioma em uso; a constante fica para quem ainda grava o texto em português.
pub const INTERRUPTED_APPROVAL: &str = "O Orquestra fechou antes da aprovação; a chamada não rodou.";
const INTERRUPTED_APPROVAL_EN: &str = "Orquestra closed before the approval; the call did not run.";
/// O app fechou com a chamada rodando: não há como saber se ela terminou. Use `interrupted_call()`, no idioma em uso.
pub const INTERRUPTED_CALL: &str = "O Orquestra fechou com a chamada em andamento.";
const INTERRUPTED_CALL_EN: &str = "Orquestra closed with the call in progress.";

/// Motivo gravado na chamada que esperava aprovação quando o app fechou, no idioma em uso.
pub fn interrupted_approval() -> &'static str {
    tr(INTERRUPTED_APPROVAL, INTERRUPTED_APPROVAL_EN)
}

/// Motivo gravado na chamada que rodava quando o app fechou, no idioma em uso.
pub fn interrupted_call() -> &'static str {
    tr(INTERRUPTED_CALL, INTERRUPTED_CALL_EN)
}

/// O que fazer com uma chamada de ferramenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolDecision {
    Allow,
    /// O usuário aprova ou nega no chat antes de a chamada seguir.
    Ask,
    /// Recusada sem perguntar (o motivo vai ao agente como resultado da ferramenta).
    Deny,
}

/// Quando publicar no GitLab ou no YouTrack pede aprovação. No chat livre, o modo de permissão da conversa decide; nas
/// filas, a publicação de cada uma (`PublicationMode::publishing_approval`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishingApproval {
    /// Sempre, em qualquer modo de permissão (menos só planejar, que recusa).
    Always,
    /// Como os comandos: o modo de permissão da conversa decide (ignorar permissões libera).
    ByPermissionMode,
}

impl PermissionMode {
    /// Regra combinada com o usuário (10/12, publicação revista em 11/12):
    /// - consultas (serviços, arquivos, git status/diff) nunca perguntam, em nenhum modo;
    /// - publicar no GitLab ou no YouTrack pede aprovação até ao ignorar permissões, se a preferência mandar; senão, segue
    ///   o modo como os comandos;
    /// - aceitar edições libera só a edição de arquivos; comandos, commit e push perguntam;
    /// - ignorar permissões libera tudo o que é local, commit e push inclusive;
    /// - só planejar recusa tudo o que altera algo.
    pub fn decide(self, access: ToolAccess, publishing: PublishingApproval) -> ToolDecision {
        use PermissionMode::*;
        match (access, self) {
            (ToolAccess::Read, _) => ToolDecision::Allow,
            (_, Plan) => ToolDecision::Deny,
            (ToolAccess::Write, _) if publishing == PublishingApproval::Always => ToolDecision::Ask,
            (ToolAccess::Edit, AcceptEdits | BypassPermissions) => ToolDecision::Allow,
            (ToolAccess::Command | ToolAccess::Write, BypassPermissions) => ToolDecision::Allow,
            (ToolAccess::Edit | ToolAccess::Command | ToolAccess::Write, _) => ToolDecision::Ask,
        }
    }
}

/// Programas que só leem (o nome sem pasta e sem `.exe`, em minúsculas), no bash e no PowerShell.
const READ_ONLY_PROGRAMS: &[&str] = &[
    "ls", "dir", "cat", "type", "head", "tail", "pwd", "rg", "grep", "findstr", "wc", "tree", "stat", "du", "echo", "sort",
    "uniq", "cut", "which", "where", "get-content", "gc", "get-childitem", "gci", "get-item", "gi", "get-location", "gl",
    "test-path", "select-string", "sls", "resolve-path", "get-filehash", "get-command", "gcm", "write-output", "select-object",
    "select", "sort-object", "measure-object", "format-table", "ft", "format-list", "fl", "cd", "set-location", "sl",
];
/// O que separa os comandos de um encadeamento (`git status && git log`): cada parte é avaliada sozinha.
const SEPARATORS: [&str; 3] = ["&&", "||", ";"];
/// Subcomandos do git que só leem.
const READ_ONLY_GIT: &[&str] = &[
    "status", "diff", "log", "show", "blame", "ls-files", "ls-tree", "rev-parse", "describe", "shortlog", "grep", "cat-file",
    "merge-base",
];
/// Opções que fazem um programa de leitura gravar arquivo ou rodar outro programa.
const UNSAFE_OPTIONS: &[&str] = &["-o", "--output", "--ext-diff", "--pre", "--exec", "--textconv"];
/// Caracteres que rodam em segundo plano, redirecionam ou embutem outro comando (os separadores são tratados à parte).
const UNSAFE_CHARS: &[char] = &['&', '>', '<', '`', '$', '{', '}', '(', ')', '\n', '\r'];

/// Grupo e acesso de um comando de terminal. Só é consulta o que, com certeza, não altera nada: programas de leitura,
/// sozinhos ou encadeados (`|`, `&&`, `||`, `;`), sem redirecionamento nem comando embutido. Na dúvida, é comando e
/// segue a regra do modo de permissão. O grupo vem do primeiro programa que não é só uma troca de pasta (`cd`).
pub fn classify_command(command: &str) -> (ToolFamily, ToolAccess) {
    let chained = SEPARATORS.iter().fold(command.to_string(), |text, separator| text.replace(separator, "|"));
    let segments: Vec<Vec<String>> = chained.split('|').map(words).collect();
    let first_program = segments.iter().filter_map(|words| words.first()).map(|program| program_name(program)).find(|name| !is_cd(name));
    let family = if first_program.as_deref() == Some("git") { ToolFamily::Git } else { ToolFamily::Terminal };
    let read_only = !chained.contains(UNSAFE_CHARS) && segments.iter().all(|words| is_read_only(words));
    (family, if read_only { ToolAccess::Read } else { ToolAccess::Command })
}

/// Subcomandos do git que levam o trabalho adiante (gravam o histórico ou enviam ao remoto).
const SENDING_GIT: &[&str] = &["commit", "push", "merge", "rebase", "tag", "cherry-pick", "revert", "am"];
/// CLIs do GitHub e do GitLab: abrem, comentam e fecham MRs e issues no serviço.
const SERVICE_CLIS: &[&str] = &["gh", "glab"];

/// O comando grava o histórico do git, envia ao remoto ou age no GitHub/GitLab (`gh`, `glab`): num pedido com escopo, que
/// não publica, ele é recusado. Lê o comando como escrito: um git montado em tempo de execução não é reconhecido.
pub fn sends_work_out(command: &str) -> bool {
    let unwrapped = without_wrapping_shell(command.trim());
    let chained = SEPARATORS.iter().fold(unwrapped.to_string(), |text, separator| text.replace(separator, "|"));
    chained.split('|').map(words).any(|words| {
        let Some((program, args)) = words.split_first() else { return false };
        match program_name(program).as_str() {
            "git" => git_subcommand(args).is_some_and(|subcommand| SENDING_GIT.contains(&subcommand)),
            "wsl" => args.iter().enumerate().any(|(i, word)| match program_name(word).as_str() {
                "git" => git_subcommand(&args[i+1..]).is_some_and(|subcommand| SENDING_GIT.contains(&subcommand)),
                name => SERVICE_CLIS.contains(&name),
            }),
            name => SERVICE_CLIS.contains(&name),
        }
    })
}

/// Opções do git antes do subcomando que levam um valor separado (`git -c chave=valor commit`).
const GIT_OPTIONS_WITH_VALUE: &[&str] = &["-c", "-C", "--git-dir", "--work-tree", "--namespace", "--exec-path", "--config-env"];

/// O subcomando do git: a primeira palavra depois das opções globais (e dos valores delas).
fn git_subcommand(args: &[String]) -> Option<&str> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if GIT_OPTIONS_WITH_VALUE.contains(&arg.as_str()) {
            args.next();
        } else if !arg.starts_with('-') {
            return Some(arg);
        }
    }
    None
}

/// Shells que embrulham o comando de verdade (o Codex no Windows manda `"...\powershell.exe" -Command "..."`).
const WRAPPING_SHELLS: &[&str] = &["powershell", "pwsh", "bash", "sh", "zsh", "cmd"];
/// Opção do shell depois da qual vem o comando embrulhado.
const WRAPPED_COMMAND_SWITCHES: &[&str] = &[" -command ", " -c ", " -lc ", " /c "];

/// O comando como a pessoa o leria, para mostrar numa linha: sem o shell que o embrulha, sem o `cd <pasta> && ` do
/// começo (o Claude Code costuma abrir assim) e só a primeira linha.
pub fn command_summary(command: &str) -> &str {
    let unwrapped = without_wrapping_shell(command.trim());
    let first_line = unwrapped.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    match first_line.strip_prefix("cd ").and_then(|rest| rest.split_once(" && ")) {
        Some((_, after)) if !after.trim().is_empty() => after.trim_start(),
        _ => first_line,
    }
}

fn without_wrapping_shell(command: &str) -> &str {
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => command.split_whitespace().next().unwrap_or_default(),
    };
    if !WRAPPING_SHELLS.contains(&program_name(program).as_str()) {
        return command;
    }
    // Minúsculas só em ASCII: as posições dos bytes continuam as mesmas do texto original.
    let lowered = command.to_ascii_lowercase();
    let Some((start, switch)) = WRAPPED_COMMAND_SWITCHES.iter().filter_map(|switch| lowered.find(switch).map(|at| (at, *switch))).min() else {
        return command;
    };
    let inner = command[start + switch.len()..].trim();
    ['"', '\''].iter().find_map(|quote| inner.strip_prefix(*quote).and_then(|rest| rest.strip_suffix(*quote))).unwrap_or(inner)
}

fn is_cd(program: &str) -> bool {
    matches!(program, "cd" | "set-location" | "sl")
}

fn words(segment: &str) -> Vec<String> {
    segment.split_whitespace().map(|word| word.trim_matches(|c| c == '"' || c == '\'').to_string()).collect()
}

/// `C:\Program Files\Git\cmd\git.exe` -> `git`.
fn program_name(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word).to_lowercase();
    name.strip_suffix(".exe").map(str::to_string).unwrap_or(name)
}

fn is_read_only(words: &[String]) -> bool {
    let Some((program, args)) = words.split_first() else { return false };
    if args.iter().any(|arg| UNSAFE_OPTIONS.iter().any(|option| arg == option || arg.starts_with(&format!("{option}=")))) {
        return false;
    }
    match program_name(program).as_str() {
        "git" => is_read_only_git(args),
        name => READ_ONLY_PROGRAMS.contains(&name),
    }
}

/// O subcomando vem logo depois do `git` (ou de `--no-pager`): opções antes dele, como `-c`, podem rodar qualquer coisa.
fn is_read_only_git(args: &[String]) -> bool {
    let args = match args.first() {
        Some(first) if first == "--no-pager" => &args[1..],
        _ => args,
    };
    let Some((subcommand, rest)) = args.split_first() else { return false };
    let only = |allowed: &[&str]| rest.iter().all(|arg| allowed.contains(&arg.as_str()));
    match subcommand.as_str() {
        "branch" => only(&["-a", "-r", "-v", "-vv", "--all", "--remotes", "--list", "--show-current"]),
        "remote" => only(&["-v", "--verbose"]),
        "stash" => rest.first().is_some_and(|action| action == "list"),
        subcommand => READ_ONLY_GIT.contains(&subcommand),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_that_record_send_or_publish_the_work_are_told_apart() {
        for command in [
            "git commit -m \"x\"",
            "git push -u origin feature/x",
            "cd C:\\repo && git -c user.name=x commit -am y",
            "git status; git push",
            "wsl.exe --distribution Debian --cd '/home/a b' --exec git push origin main",
            "wsl -d Debian -- git commit -m teste",
            "glab mr create --fill",
            "gh pr comment 3 --body ok",
            r#""C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe" -Command "git push""#,
        ] {
            assert!(sends_work_out(command), "{command}");
        }
        for command in ["git status", "git diff --stat", "git add .", "npm test", "cargo build", "echo commit", "git log --grep push"] {
            assert!(!sends_work_out(command), "{command}");
        }
    }

    #[test]
    fn the_command_summary_drops_the_wrapping_shell_and_the_cd_prefix() {
        let codex = r#""C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe" -Command "Write-Output oi; Get-ChildItem""#;
        assert_eq!(command_summary(codex), "Write-Output oi; Get-ChildItem");
        assert_eq!(command_summary("bash -lc 'cargo test --quiet'"), "cargo test --quiet");
        assert_eq!(command_summary("cd \"C:/repo\" && npm test\nnpm run lint"), "npm test");
        assert_eq!(command_summary("git status"), "git status");
        assert_eq!(command_summary("shellcheck -c script.sh"), "shellcheck -c script.sh", "só shells conhecidos");
    }

    #[test]
    fn reads_never_ask_and_publishing_needs_approval_when_the_preference_says_so() {
        for mode in PermissionMode::ALL {
            for publishing in [PublishingApproval::Always, PublishingApproval::ByPermissionMode] {
                assert_eq!(mode.decide(ToolAccess::Read, publishing), ToolDecision::Allow, "{}", mode.key());
            }
        }
        let always = |mode: PermissionMode| mode.decide(ToolAccess::Write, PublishingApproval::Always);
        assert_eq!(always(PermissionMode::Ask), ToolDecision::Ask);
        assert_eq!(always(PermissionMode::AcceptEdits), ToolDecision::Ask);
        assert_eq!(always(PermissionMode::Plan), ToolDecision::Deny);
        assert_eq!(always(PermissionMode::BypassPermissions), ToolDecision::Ask, "pergunta até ao ignorar permissões");
        // Sem a preferência, publicar segue o modo como um comando.
        let by_mode = |mode: PermissionMode| mode.decide(ToolAccess::Write, PublishingApproval::ByPermissionMode);
        assert_eq!(by_mode(PermissionMode::Ask), ToolDecision::Ask);
        assert_eq!(by_mode(PermissionMode::AcceptEdits), ToolDecision::Ask);
        assert_eq!(by_mode(PermissionMode::Plan), ToolDecision::Deny);
        assert_eq!(by_mode(PermissionMode::BypassPermissions), ToolDecision::Allow);
    }

    #[test]
    fn edits_and_commands_follow_the_mode() {
        let decide = |mode: PermissionMode| {
            (mode.decide(ToolAccess::Edit, PublishingApproval::Always), mode.decide(ToolAccess::Command, PublishingApproval::Always))
        };
        assert_eq!(decide(PermissionMode::Ask), (ToolDecision::Ask, ToolDecision::Ask));
        assert_eq!(decide(PermissionMode::AcceptEdits), (ToolDecision::Allow, ToolDecision::Ask));
        assert_eq!(decide(PermissionMode::Plan), (ToolDecision::Deny, ToolDecision::Deny));
        assert_eq!(decide(PermissionMode::BypassPermissions), (ToolDecision::Allow, ToolDecision::Allow));
    }

    #[test]
    fn unknown_tools_count_as_writes() {
        assert_eq!(ToolAccess::known_or_write(Some(ToolAccess::Read)), ToolAccess::Read);
        assert_eq!(ToolAccess::known_or_write(None), ToolAccess::Write);
    }

    #[test]
    fn only_certain_reads_skip_the_approval() {
        for read in [
            "git status",
            "git --no-pager diff --stat",
            "git log --oneline -5",
            "C:/Git/cmd/git.exe show HEAD",
            "git branch -a",
            "git stash list",
            "ls -la src",
            "Get-ChildItem -Force | Select-Object Name,Mode",
            "rg 'fn main' core/src",
            "cat package.json | head -20",
            r#"cd "C:/Users/x/trabalho" && cat ola.txt"#,
            "git status; git log -1",
            "ls x || dir x",
        ] {
            assert_eq!(classify_command(read).1, ToolAccess::Read, "{read}");
        }
        for command in [
            "git commit -m teste",
            "git push origin main",
            "git branch -D velha",
            "git -c alias.status=!rm status",
            "git diff --output=saida.txt",
            "npm test",
            "echo oi > b.txt",
            "git status; rm -rf x",
            "git status && npm install",
            "cd pasta && npm test",
            "git status & rm x",
            "cat $(ls)",
            "ls | Remove-Item",
            "rg --pre ./script.sh x",
            "sort -o saida.txt entrada.txt",
            "Get-ChildItem | ForEach-Object { Remove-Item $_ }",
            "",
        ] {
            assert_eq!(classify_command(command).1, ToolAccess::Command, "{command}");
        }
        assert_eq!(classify_command("git push").0, ToolFamily::Git);
        assert_eq!(classify_command("npm test").0, ToolFamily::Terminal);
        assert_eq!(classify_command("cd repo && git log").0, ToolFamily::Git, "a troca de pasta não define o grupo");
    }

    #[test]
    fn interruption_reasons_follow_the_language() {
        use crate::domain::locale::{with_locale, Locale};
        assert_eq!(interrupted_approval(), INTERRUPTED_APPROVAL);
        assert_eq!(interrupted_call(), INTERRUPTED_CALL);
        assert!(with_locale(Locale::En, interrupted_approval).starts_with("Orquestra closed before the approval"));
        assert!(with_locale(Locale::En, interrupted_call).starts_with("Orquestra closed with the call"));
    }
}
