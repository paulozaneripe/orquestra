//! Servidor MCP local: um programa que fala JSON-RPC pela entrada e saída padrão, uma mensagem por linha. O processo fica
//! aberto entre as chamadas e termina com o núcleo (Job Object) ou quando a conexão é solta.
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::oneshot;

use super::{timeout_message, McpChannel};
use crate::adapters::outbound::tools::mcp_protocol::{reply_result, PROTOCOL_VERSION};
use crate::application::ports::McpTarget;
use crate::domain::locale::{locale, Locale};
use crate::domain::mcp_server::McpTransport;

/// Linhas do stderr guardadas para explicar por que o servidor parou.
const STDERR_LINES: usize = 12;
/// Extensões executáveis quando o Windows não informa `PATHEXT`.
const DEFAULT_EXTENSIONS: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

type Reply = Result<Value, String>;
type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Reply>>>>;

pub(super) struct StdioChannel {
    name: String,
    stdin: Arc<tokio::sync::Mutex<ChildStdin>>,
    pending: Pending,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    /// Soltar o canal encerra o processo (`kill_on_drop`).
    _child: Child,
}

impl StdioChannel {
    /// Inicia o programa e faz a abertura do MCP (`initialize` e o aviso `notifications/initialized`).
    pub(super) async fn open(target: &McpTarget, timeout: Duration) -> Result<Self, String> {
        let McpTransport::Stdio { command, args, .. } = &target.transport else {
            unreachable!("canal stdio aberto para um servidor HTTP")
        };
        let mut process = Command::new(resolve_program(command));
        process
            .args(args)
            .envs(target.secrets.iter().map(|(name, value)| (name.as_str(), value.as_str())))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(home) = home_dir() {
            process.current_dir(home);
        }
        // Sem janela de console (CREATE_NO_WINDOW).
        #[cfg(windows)]
        process.creation_flags(0x0800_0000);
        let mut child = process.spawn().map_err(|error| start_error(&target.name, command, &error))?;
        let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err(start_error(&target.name, command, &std::io::Error::other("stdio")));
        };

        let channel = Self {
            name: target.name.clone(),
            stdin: Arc::new(tokio::sync::Mutex::new(stdin)),
            pending: Pending::default(),
            next_id: AtomicU64::new(1),
            closed: Arc::new(AtomicBool::new(false)),
            stderr: Arc::default(),
            _child: child,
        };
        tokio::spawn(read_stderr(target.name.clone(), stderr, channel.stderr.clone()));
        tokio::spawn(read_stdout(
            stdout,
            channel.stdin.clone(),
            channel.pending.clone(),
            channel.closed.clone(),
            Ending { name: target.name.clone(), stderr: channel.stderr.clone() },
        ));

        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "Orquestra", "version": env!("CARGO_PKG_VERSION") },
        });
        channel.request("initialize", params, timeout).await?;
        channel.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
        Ok(channel)
    }

    async fn send(&self, message: &Value) -> Result<(), String> {
        write_line(&self.stdin, message).await.map_err(|_| self.ending().message())
    }

    fn ending(&self) -> Ending {
        Ending { name: self.name.clone(), stderr: self.stderr.clone() }
    }
}

#[async_trait]
impl McpChannel for StdioChannel {
    async fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        if self.is_closed() {
            return Err(self.ending().message());
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, sender);
        if let Err(error) = self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await {
            self.pending.lock().unwrap().remove(&id);
            return Err(error);
        }
        match tokio::time::timeout(timeout, receiver).await {
            Ok(Ok(reply)) => reply,
            // O leitor soltou o pedido: o processo terminou.
            Ok(Err(_)) => Err(self.ending().message()),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(timeout_message(&self.name, timeout))
            }
        }
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
}

/// Explica o fim do processo com as últimas linhas que ele escreveu no stderr.
struct Ending {
    name: String,
    stderr: Arc<Mutex<VecDeque<String>>>,
}

impl Ending {
    fn message(&self) -> String {
        let lines: Vec<String> = self.stderr.lock().unwrap().iter().cloned().collect();
        let name = &self.name;
        match (lines.is_empty(), locale()) {
            (true, Locale::PtBr) => format!("O servidor {name} encerrou."),
            (true, Locale::En) => format!("The server {name} ended."),
            (false, Locale::PtBr) => format!("O servidor {name} encerrou. Últimas mensagens dele:\n{}", lines.join("\n")),
            (false, Locale::En) => format!("The server {name} ended. Its last messages:\n{}", lines.join("\n")),
        }
    }
}

async fn write_line(stdin: &tokio::sync::Mutex<ChildStdin>, message: &Value) -> std::io::Result<()> {
    let mut line = message.to_string();
    line.push('\n');
    let mut stdin = stdin.lock().await;
    stdin.write_all(line.as_bytes()).await?;
    stdin.flush().await
}

/// Lê as respostas do servidor e entrega cada uma ao pedido que espera por ela. Pedidos do servidor ao Orquestra (ping,
/// raízes) são respondidos aqui; avisos são ignorados. No fim do processo, os pedidos pendentes falham.
async fn read_stdout(
    stdout: tokio::process::ChildStdout,
    stdin: Arc<tokio::sync::Mutex<ChildStdin>>,
    pending: Pending,
    closed: Arc<AtomicBool>,
    ending: Ending,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            // Alguns servidores escrevem logs na saída padrão: não são mensagens do protocolo.
            if !line.trim().is_empty() {
                eprintln!("[mcp {}] {line}", ending.name);
            }
            continue;
        };
        if let Some(method) = message["method"].as_str() {
            if let Some(id) = message.get("id") {
                let _ = write_line(&stdin, &answer_server_request(id, method)).await;
            }
            continue;
        }
        let Some(id) = message["id"].as_u64() else { continue };
        if let Some(sender) = pending.lock().unwrap().remove(&id) {
            let _ = sender.send(reply_result(&message));
        }
    }
    closed.store(true, Ordering::Relaxed);
    let message = ending.message();
    for (_, sender) in pending.lock().unwrap().drain() {
        let _ = sender.send(Err(message.clone()));
    }
}

/// Resposta aos pedidos que o servidor faz ao Orquestra: `ping` e a lista de raízes (nenhuma); o resto não é suportado.
fn answer_server_request(id: &Value, method: &str) -> Value {
    match method {
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "roots/list" => json!({ "jsonrpc": "2.0", "id": id, "result": { "roots": [] } }),
        _ => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Method not supported: {method}") } }),
    }
}

/// Repete o stderr no log do núcleo e guarda as últimas linhas para a mensagem de erro.
async fn read_stderr(name: String, stderr: tokio::process::ChildStderr, tail: Arc<Mutex<VecDeque<String>>>) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        eprintln!("[mcp {name}] {line}");
        let mut tail = tail.lock().unwrap();
        if tail.len() == STDERR_LINES {
            tail.pop_front();
        }
        tail.push_back(line);
    }
}

fn start_error(name: &str, command: &str, error: &std::io::Error) -> String {
    match (error.kind(), locale()) {
        (std::io::ErrorKind::NotFound, Locale::PtBr) => format!(
            "Não foi possível iniciar o servidor {name}: o comando \"{command}\" não foi encontrado. Confira se ele está \
             instalado e no PATH."
        ),
        (std::io::ErrorKind::NotFound, Locale::En) => format!(
            "Could not start the server {name}: the command \"{command}\" was not found. Check that it is installed and on \
             the PATH."
        ),
        (_, Locale::PtBr) => format!("Não foi possível iniciar o servidor {name}: {error}"),
        (_, Locale::En) => format!("Could not start the server {name}: {error}"),
    }
}

/// Pasta do usuário: o servidor não roda na pasta do app.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).filter(|dir| dir.is_dir())
}

/// Caminho do programa como o terminal o acharia: `npx` vira `...\npx.cmd` (o Windows só acha `.exe` sozinho). Sem
/// achar, devolve o comando como veio e o erro do início explica.
fn resolve_program(command: &str) -> PathBuf {
    let path = Path::new(command);
    let extensions = executable_extensions();
    let candidates = |base: &Path| -> Vec<PathBuf> {
        if base.extension().is_some() {
            vec![base.to_path_buf()]
        } else {
            extensions.iter().map(|extension| PathBuf::from(format!("{}{extension}", base.display()))).collect()
        }
    };
    let has_folder = path.components().count() > 1 || path.is_absolute();
    let found = if has_folder {
        candidates(path).into_iter().find(|candidate| candidate.is_file())
    } else {
        std::env::var_os("PATH")
            .map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .flat_map(|folder| candidates(&folder.join(path)))
            .find(|candidate| candidate.is_file())
    };
    found.unwrap_or_else(|| path.to_path_buf())
}

fn executable_extensions() -> Vec<String> {
    std::env::var("PATHEXT")
        .ok()
        .map(|value| value.split(';').filter(|e| !e.is_empty()).map(str::to_lowercase).collect::<Vec<_>>())
        .filter(|list| !list.is_empty())
        .unwrap_or_else(|| DEFAULT_EXTENSIONS.iter().map(|e| e.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_ping_and_roots_and_refuses_the_rest() {
        assert_eq!(answer_server_request(&json!(7), "ping"), json!({ "jsonrpc": "2.0", "id": 7, "result": {} }));
        assert_eq!(answer_server_request(&json!("r"), "roots/list")["result"], json!({ "roots": [] }));
        assert_eq!(answer_server_request(&json!(1), "sampling/createMessage")["error"]["code"], -32601);
    }

    #[test]
    fn finds_programs_without_extension_on_the_path() {
        // O próprio executável dos testes: com pasta e sem a extensão, ele é achado pela lista de extensões.
        let exe = std::env::current_exe().unwrap();
        let without_extension = exe.with_extension("");
        assert_eq!(resolve_program(&without_extension.display().to_string()), exe);
        assert_eq!(resolve_program("programa-que-nao-existe-orquestra"), PathBuf::from("programa-que-nao-existe-orquestra"));
    }

    #[tokio::test]
    async fn a_missing_program_explains_itself() {
        let target = McpTarget {
            server_id: "x".into(),
            name: "Teste".into(),
            transport: McpTransport::Stdio { command: "programa-que-nao-existe-orquestra".into(), args: vec![], env: vec![] },
            secrets: vec![],
        };
        let error = StdioChannel::open(&target, Duration::from_secs(5)).await.err().unwrap();
        assert!(error.contains("\"programa-que-nao-existe-orquestra\""), "{error}");
    }
}
