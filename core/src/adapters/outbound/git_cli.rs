//! Ferramentas git, ssh e gpg da máquina, via linha de comando.
//! Só os arquivos .pub de ~/.ssh são lidos; chaves privadas nunca são abertas.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command;

use super::git_workspace::ssh_program;
use crate::application::ports::{GitEnvironment, GitToolkit, GpgKeyInfo, SshCheck, SshKeyInfo};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::setup::private_key_path_of;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const SSH_TIMEOUT: Duration = Duration::from_secs(25);
/// Respostas do `ssh -T` com a chave aceita: "Welcome to GitLab, @ana!" e "Hi ana! You've successfully authenticated...".
const SSH_WELCOMES: [&str; 2] = ["Welcome to GitLab", "successfully authenticated"];

pub struct CliGitToolkit;

struct CommandOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

/// Executa sem abrir janela de console e com tempo limite; `None` quando o programa não existe ou estoura o tempo.
async fn run(program: &str, args: &[&str], timeout: Duration) -> Option<CommandOutput> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(timeout, command.output()).await.ok()?.ok()?;
    Some(CommandOutput {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

async fn git_global_config(key: &str) -> Option<String> {
    run("git", &["config", "--global", "--get", key], COMMAND_TIMEOUT)
        .await
        .filter(|o| o.success && !o.stdout.is_empty())
        .map(|o| o.stdout)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

async fn list_ssh_keys() -> Vec<SshKeyInfo> {
    let Some(ssh_dir) = home_dir().map(|home| home.join(".ssh")) else { return vec![] };
    let Ok(entries) = fs::read_dir(&ssh_dir) else { return vec![] };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|ext| ext == "pub")).collect();
    paths.sort();

    let mut keys = Vec::new();
    for path in paths {
        let Ok(content) = fs::read_to_string(&path) else { continue };
        let Some((key_type, comment)) = parse_public_key(&content) else { continue };
        let public_key_path = path.to_string_lossy().into_owned();
        let fingerprint = run("ssh-keygen", &["-lf", &public_key_path], COMMAND_TIMEOUT)
            .await
            .filter(|o| o.success)
            .and_then(|o| parse_fingerprint(&o.stdout));
        let has_private_key = Path::new(&private_key_path_of(&public_key_path)).is_file();
        keys.push(SshKeyInfo { public_key_path, key_type, comment, fingerprint, has_private_key });
    }
    keys
}

/// Localiza o gpg: configuração do git, PATH ou o embutido no Git for Windows (usr/bin/gpg.exe).
async fn find_gpg_program() -> Option<String> {
    if let Some(configured) = git_global_config("gpg.program").await {
        return Some(configured);
    }
    if run("gpg", &["--version"], COMMAND_TIMEOUT).await.is_some_and(|o| o.success) {
        return Some("gpg".into());
    }
    let exec_path = run("git", &["--exec-path"], COMMAND_TIMEOUT).await.filter(|o| o.success)?.stdout;
    // <git>/mingw64/libexec/git-core -> <git>/usr/bin/gpg.exe
    let bundled = Path::new(&exec_path).ancestors().nth(3)?.join("usr").join("bin").join("gpg.exe");
    bundled.is_file().then(|| bundled.to_string_lossy().replace('\\', "/"))
}

async fn list_gpg_keys(program: &str) -> Vec<GpgKeyInfo> {
    run(program, &["--list-secret-keys", "--keyid-format=long", "--with-colons"], COMMAND_TIMEOUT)
        .await
        .filter(|o| o.success)
        .map(|o| parse_gpg_secret_keys(&o.stdout))
        .unwrap_or_default()
}

#[async_trait]
impl GitToolkit for CliGitToolkit {
    async fn detect(&self) -> GitEnvironment {
        let git_version = run("git", &["--version"], COMMAND_TIMEOUT)
            .await
            .filter(|o| o.success)
            .map(|o| o.stdout.trim_start_matches("git version ").to_string());
        let gpg_program = find_gpg_program().await;
        let gpg_keys = match &gpg_program {
            Some(program) => list_gpg_keys(program).await,
            None => vec![],
        };
        GitEnvironment {
            git_version,
            suggested_user_name: git_global_config("user.name").await,
            suggested_user_email: git_global_config("user.email").await,
            ssh_keys: list_ssh_keys().await,
            gpg_program,
            gpg_keys,
        }
    }

    async fn test_ssh(&self, host: &str, private_key_path: &str, service: &str) -> SshCheck {
        let target = format!("git@{host}");
        let args = [
            "-i", private_key_path,
            "-o", "IdentitiesOnly=yes",
            "-o", "BatchMode=yes",
            "-o", "ConnectTimeout=10",
            "-o", "StrictHostKeyChecking=accept-new",
            "-T", &target,
        ];
        // O mesmo cliente SSH do fetch e do push dos agentes: o teste reflete o uso real.
        match run(&ssh_program(), &args, SSH_TIMEOUT).await {
            None => SshCheck {
                ok: false,
                message: tr(
                    "Não foi possível executar o ssh ou a conexão demorou demais.",
                    "Could not run ssh, or the connection took too long.",
                )
                .into(),
                account: None,
            },
            Some(output) => interpret_ssh_output(&format!("{}\n{}", output.stdout, output.stderr), service),
        }
    }
}

/// `ssh-ed25519 AAAA... ana@maquina` -> ("ssh-ed25519", "ana@maquina").
fn parse_public_key(content: &str) -> Option<(String, String)> {
    let mut parts = content.lines().next()?.split_whitespace();
    let key_type = parts.next()?.to_string();
    parts.next()?; // material da chave pública
    Some((key_type, parts.collect::<Vec<_>>().join(" ")))
}

/// `256 SHA256:abc... ana@maquina (ED25519)` -> `SHA256:abc...`.
fn parse_fingerprint(output: &str) -> Option<String> {
    output.split_whitespace().nth(1).filter(|f| f.contains(':')).map(String::from)
}

/// Saída `--with-colons`: linha `sec` (campo 5 = id longo) seguida da primeira `uid` válida (campo 10 = nome e e-mail).
/// Nomes revogados (`r`) ou expirados (`e`) no campo 2 ficam de fora: depois de trocar o nome, vale o novo.
fn parse_gpg_secret_keys(output: &str) -> Vec<GpgKeyInfo> {
    let mut keys: Vec<GpgKeyInfo> = Vec::new();
    for line in output.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        match fields.first() {
            Some(&"sec") if fields.len() > 4 => keys.push(GpgKeyInfo { key_id: fields[4].to_string(), user_id: String::new() }),
            Some(&"uid") if fields.len() > 9 && !matches!(fields[1], "r" | "e") => {
                if let Some(last) = keys.last_mut().filter(|k| k.user_id.is_empty()) {
                    last.user_id = fields[9].to_string();
                }
            }
            _ => {}
        }
    }
    keys
}

/// O host responde com uma saudação quando a chave é aceita (o ssh -T não abre shell); `service` = GitLab ou GitHub.
fn interpret_ssh_output(output: &str, service: &str) -> SshCheck {
    if let Some(welcome) = output.lines().find(|line| SSH_WELCOMES.iter().any(|welcome| line.contains(welcome))) {
        let account = greeted_account(welcome);
        let message = match (locale(), &account) {
            (Locale::PtBr, Some(account)) => format!("Conexão OK: o {service} reconheceu a chave como {account}."),
            (Locale::PtBr, None) => format!("Conexão OK: o {service} aceitou a chave."),
            (Locale::En, Some(account)) => format!("Connection OK: {service} recognized the key as {account}."),
            (Locale::En, None) => format!("Connection OK: {service} accepted the key."),
        };
        return SshCheck { ok: true, message, account };
    }
    let message = match (locale(), output) {
        (Locale::PtBr, o) if o.contains("Permission denied") => format!(
            "A chave não foi aceita pelo {service}. Confira se ela está cadastrada no seu perfil (nas chaves SSH da conta)."
        ),
        (Locale::En, o) if o.contains("Permission denied") => {
            format!("{service} did not accept the key. Check that it is registered in your profile (the account's SSH keys).")
        }
        (Locale::PtBr, o) if o.contains("Could not resolve hostname") => {
            format!("O endereço do {service} não foi encontrado. Confira a URL da integração.")
        }
        (Locale::En, o) if o.contains("Could not resolve hostname") => {
            format!("The {service} address was not found. Check the integration URL.")
        }
        (_, o) if o.contains("passphrase") || o.contains("bad permissions") => tr(
            "A chave tem senha ou permissões inválidas. Adicione-a ao ssh-agent (ssh-add) e tente de novo.",
            "The key has a passphrase or invalid permissions. Add it to ssh-agent (ssh-add) and try again.",
        )
        .to_string(),
        (Locale::PtBr, o) if o.contains("timed out") || o.contains("Connection refused") => {
            format!("Não foi possível conectar ao {service} pela porta SSH (22). Verifique a rede ou a VPN.")
        }
        (Locale::En, o) if o.contains("timed out") || o.contains("Connection refused") => {
            format!("Could not connect to {service} on the SSH port (22). Check the network or the VPN.")
        }
        (locale, o) => {
            let no_reply = tr("sem resposta do servidor", "no reply from the server");
            let detail = o.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or(no_reply);
            match locale {
                Locale::PtBr => format!("O {service} não confirmou a autenticação SSH: {detail}"),
                Locale::En => format!("{service} did not confirm the SSH authentication: {detail}"),
            }
        }
    };
    SshCheck { ok: false, message, account: None }
}

/// Conta da saudação do host: `Welcome to GitLab, @ana!` -> `@ana`; `Hi ana! You've successfully authenticated...` -> `ana`.
fn greeted_account(welcome: &str) -> Option<String> {
    let welcome = welcome.trim();
    let name = match welcome.strip_prefix("Hi ") {
        Some(rest) => rest.split('!').next(),
        None => welcome.split_once(", ").map(|(_, rest)| rest.trim_end_matches('!')),
    };
    name.map(str::trim).filter(|name| !name.is_empty() && !name.contains(' ')).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_public_key_type_and_comment() {
        assert_eq!(parse_public_key("ssh-ed25519 AAAAC3Nz ana@maquina\n"), Some(("ssh-ed25519".into(), "ana@maquina".into())));
        assert_eq!(parse_public_key("ssh-rsa AAAAB3"), Some(("ssh-rsa".into(), String::new())));
        assert_eq!(parse_public_key(""), None);
    }

    #[test]
    fn parses_fingerprint() {
        assert_eq!(parse_fingerprint("256 SHA256:Xyz123 ana@maquina (ED25519)"), Some("SHA256:Xyz123".into()));
        assert_eq!(parse_fingerprint("erro"), None);
    }

    #[test]
    fn parses_gpg_keys_with_first_uid() {
        let output = "sec:u:255:22:ABCDEF0123456789:1700000000::::::scESC:::+:::23::0:\n\
                      fpr:::::::::FINGERPRINT:\n\
                      uid:u::::1700000000::HASH::Ana Souza <ana@empresa.com>::::::::::0:\n\
                      uid:u::::1700000000::HASH::Ana (pessoal) <ana@pessoal.com>::::::::::0:\n\
                      ssb:u:255:18:1111222233334444:1700000000::::::e:::+:::23:\n\
                      sec:u:3072:1:9999888877776666:1600000000::::::scESC:::+:::23::0:\n\
                      uid:u::::1600000000::HASH::Outra <outra@x.com>::::::::::0:";
        let keys = parse_gpg_secret_keys(output);
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].key_id, "ABCDEF0123456789");
        assert_eq!(keys[0].user_id, "Ana Souza <ana@empresa.com>");
        assert_eq!(keys[1].user_id, "Outra <outra@x.com>");
    }

    #[test]
    fn skips_revoked_and_expired_gpg_uids() {
        let output = "sec:u:255:22:ABCDEF0123456789:1700000000::::::scESC:::+:::23::0:\n\
                      uid:r::::1700000000::HASH::ana.antiga <ana@x.com>::::::::::0:\n\
                      uid:e::::1700000000::HASH::ana.expirada <ana@x.com>::::::::::0:\n\
                      uid:u::::1700000000::HASH::ana <ana@x.com>::::::::::0:";
        assert_eq!(parse_gpg_secret_keys(output)[0].user_id, "ana <ana@x.com>");
    }

    #[test]
    fn interprets_gitlab_and_github_ssh_responses() {
        let ok = interpret_ssh_output("Welcome to GitLab, @ana!\n", "GitLab");
        assert!(ok.ok);
        let expected = ("Conexão OK: o GitLab reconheceu a chave como @ana.", Some("@ana"));
        assert_eq!((ok.message.as_str(), ok.account.as_deref()), expected);

        let denied = interpret_ssh_output("git@gitlab.empresa.com: Permission denied (publickey).", "GitLab");
        assert!(!denied.ok);
        assert!(denied.message.contains("não foi aceita"));
        let denied_in_english =
            crate::domain::locale::with_locale(Locale::En, || interpret_ssh_output("git@x: Permission denied (publickey).", "GitHub"));
        assert!(denied_in_english.message.starts_with("GitHub did not accept the key"), "{}", denied_in_english.message);

        let github = interpret_ssh_output("Hi ana! You've successfully authenticated, but GitHub does not provide shell access.", "GitHub");
        assert!(github.ok);
        assert_eq!(github.message, "Conexão OK: o GitHub reconheceu a chave como ana.");
        assert_eq!(github.account.as_deref(), Some("ana"));
        assert_eq!(denied.account, None);
    }
}
