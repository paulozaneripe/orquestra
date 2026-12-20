//! Claude pela CLI do Claude Code, logada com a assinatura do claude.ai do usuário (sem chave de API nem créditos).
//! Cada resposta roda `claude -p` em modo de streaming JSON: o pedido entra pelo stdin e os trechos do texto chegam
//! nos mesmos eventos da Messages API (`stream_event`).
//!
//! O Claude Code roda com uma pasta própria do Orquestra (`CLAUDE_CONFIG_DIR`) e por isso com um login próprio,
//! separado do Claude Code do terminal: trocar a conta num não derruba o outro.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::cli::{self, CliAccount, CliProgram, CliProviderState, PromptPart, RunEnd, RunFolder};
use crate::application::ports::{
    ActivityKind, CancelSignal, ChatActivity, ChatOutcome, ChatRequest, ContentBlock, LlmProvider, SignIn, StopReason, TokenSink, TokenUsage, ToolEndpoint, TOOL_CALL_TIMEOUT_SECS,
    TOOL_SERVER_NAME, TOOL_TOKEN_ENV,
};
use crate::domain::attachment::AttachmentKind;
use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::provider::{first_model_in_families, models_in_families, ModelInfo, ProviderAccount, ProviderInfo};
use crate::domain::tools::command_summary;

/// Id persistido em conversas e agentes desde a versão com a API da Anthropic: não renomear.
pub const PROVIDER_ID: &str = "anthropic";
const CONTEXT_WINDOW: u64 = 1_000_000;
/// A CLI não lista modelos: estes são os atuais da assinatura, do mais capaz ao mais barato.
const MODELS: [(&str, &str); 4] = [
    ("claude-fable-5-2", "Claude Fable 5.2"),
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
];
/// Até ler o `claude --help`: os níveis de `--effort` do Claude Code 2.1.341. A CLI não informa níveis por modelo, então
/// os que `--effort` aceita valem para todos os modelos.
const DEFAULT_EFFORT_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// Sem o CLAUDE.md e a memória automática do usuário: o agente recebe só as instruções do Orquestra. (O `--safe-mode`,
/// que também isola, desliga os servidores MCP do `--mcp-config`.)
const ISOLATION_ENV: [(&str, &str); 2] = [("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"), ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")];
/// Pasta do Claude Code dentro da pasta de dados do Orquestra (`CLAUDE_CONFIG_DIR`): o login e a configuração só do
/// Orquestra, separados do Claude Code do terminal. Trocar a conta aqui não mexe na de lá, e o agente não vê as
/// configurações pessoais do usuário.
const CONFIG_FOLDER: &str = "claude";
/// Para títulos e tarefas curtas: Haiku, o mais leve.
const UTILITY_FAMILIES: &[&str] = &["Claude Haiku"];

static CLAUDE_CODE: CliProgram = CliProgram {
    name: "Claude Code",
    command: "claude",
    // Instalador nativo do Claude Code no Windows.
    known_locations: &[("USERPROFILE", ".local/bin/claude.exe")],
};

pub struct ClaudeCodeProvider {
    state: CliProviderState,
    /// `CLAUDE_CONFIG_DIR` das chamadas.
    config_dir: PathBuf,
}

impl ClaudeCodeProvider {
    pub fn new(data_dir: &Path) -> Self {
        let models = MODELS
            .iter()
            .map(|(id, name)| ModelInfo::from_display_name(id, name).with_limits(Some(CONTEXT_WINDOW), Effort::list(&DEFAULT_EFFORT_LEVELS)))
            .collect();
        let config_dir = data_dir.join(CONFIG_FOLDER);
        if let Err(error) = std::fs::create_dir_all(&config_dir) {
            eprintln!("[orquestra-core] pasta do Claude Code não criada ({}): {error}", config_dir.display());
        }
        Self { state: CliProviderState::new(&CLAUDE_CODE, PROVIDER_ID, "Claude", "Anthropic", models), config_dir }
    }

    fn env(&self) -> [(&'static str, &OsStr); 1] {
        [("CLAUDE_CONFIG_DIR", self.config_dir.as_os_str())]
    }
}

#[async_trait]
impl LlmProvider for ClaudeCodeProvider {
    fn id(&self) -> &str {
        self.state.id()
    }

    fn info(&self) -> ProviderInfo {
        self.state.info()
    }

    /// Imagens, PDF (como documento) e texto.
    fn accepts_attachment(&self, _: AttachmentKind) -> bool {
        true
    }

    fn utility_model(&self, conversation_model: &str) -> Option<String> {
        first_model_in_families(&self.state.models(), UTILITY_FAMILIES).or_else(|| Some(conversation_model.to_string()))
    }

    fn utility_models(&self) -> Vec<String> {
        models_in_families(&self.state.models(), UTILITY_FAMILIES)
    }

    /// Confere o login e lê os níveis de esforço da versão instalada (uma CLI nova pode trazer níveis novos).
    async fn refresh(&self) -> Result<(), String> {
        let account = self.state.verify(|program| check_login(program, self.env())).await;
        let Some(program) = account.program else { return Ok(()) };
        let help = cli::run_quick(&program, &["--help"], &self.env()).await?;
        let levels = parse_effort_levels(&help.stdout)
            .ok_or_else(|| match locale() {
                Locale::PtBr => format!("A ajuda do {} não trouxe os níveis de esforço; ficam os conhecidos.", CLAUDE_CODE.name),
                Locale::En => format!("The {} help did not list the effort levels; the known ones stay.", CLAUDE_CODE.name),
            })?;
        self.state.replace_models(self.state.models().into_iter().map(|model| model.with_effort_levels(levels.clone())).collect());
        Ok(())
    }

    /// Login com a assinatura do claude.ai na pasta do Orquestra (abre o navegador). Com uma conta já logada, troca por
    /// outra; se o login for cancelado, a atual continua.
    async fn sign_in(&self, cancel: &CancelSignal) -> Result<SignIn, String> {
        let program = self.state.installed_program()?;
        cli::sign_in(&CLAUDE_CODE, &program, &["auth", "login", "--claudeai"], &self.env(), cancel).await
    }

    async fn stream_chat(&self, request: ChatRequest, sink: &dyn TokenSink, cancel: &CancelSignal) -> Result<ChatOutcome, String> {
        let program = self.state.usable_program()?;
        let run = RunFolder::create()?;
        let system_prompt = request.system_prompt.as_deref().filter(|s| !s.trim().is_empty());
        let system_file = system_prompt.map(|prompt| run.write("instrucoes.md", prompt.as_bytes())).transpose()?;
        let tool_files = match &request.tools {
            Some(tools) => Some(ToolFiles {
                mcp_config: run.write("ferramentas.json", tool_server_config(tools).as_bytes())?,
                hook_settings: run.write("hooks.json", hook_settings(&tools.hook_url)?.as_bytes())?,
            }),
            None => None,
        };
        let args = arguments(&request, system_file.as_deref(), tool_files.as_ref());
        let mut input = serde_json::to_vec(&user_message(&cli::prompt_parts(&request.messages))).map_err(|e| e.to_string())?;
        input.push(b'\n');
        let timeout = (TOOL_CALL_TIMEOUT_SECS * 1000).to_string();
        let mut env: Vec<(&str, &OsStr)> = ISOLATION_ENV.iter().map(|(name, value)| (*name, OsStr::new(*value))).collect();
        env.extend(self.env());
        if let Some(tools) = &request.tools {
            env.extend([(TOOL_TOKEN_ENV, OsStr::new(&tools.token)), ("MCP_TOOL_TIMEOUT", OsStr::new(&timeout))]);
        }
        env.extend(cli::workspace_env(&request.workspace));
        let working_dir = cli::working_dir(&request.workspace, &run);

        let mut reader = OutputReader::default();
        let end = cli::run_streaming(&program, &args, &env, &working_dir, input, cancel, |line| reader.apply(line, sink)).await?;
        reader.finish(end)
    }
}

/// `claude auth status` responde em JSON: `loggedIn` diz se há conta, e com ela vêm o e-mail e o plano.
async fn check_login(program: PathBuf, env: [(&'static str, &OsStr); 1]) -> CliAccount {
    let output = match cli::run_quick(&program, &["auth", "status"], &env).await {
        Ok(output) => output,
        Err(error) => return CliAccount::check_failed(program, error),
    };
    let status: Value = serde_json::from_str(output.stdout.trim()).unwrap_or(Value::Null);
    if status["loggedIn"].as_bool() != Some(true) {
        return CliAccount::needs_sign_in(program, sign_in_hint);
    }
    CliAccount::ready_as(program, account_of(&status))
}

/// Quem está logado, pelo `claude auth status`.
fn account_of(status: &Value) -> ProviderAccount {
    let text = |key: &str| status[key].as_str().map(str::trim).filter(|value| !value.is_empty()).map(str::to_string);
    ProviderAccount { email: text("email"), plan: text("subscriptionType") }
}

/// Aviso de login do Claude Code, no idioma em uso.
fn sign_in_hint() -> &'static str {
    tr(
        "Entre com a sua conta do claude.ai. O Orquestra usa um login próprio do Claude Code, separado do terminal.",
        "Sign in with your claude.ai account. Orquestra uses its own Claude Code sign-in, separate from the terminal.",
    )
}

/// Os níveis da opção `--effort` no `claude --help`, na ordem da CLI. A explicação da opção pode quebrar linha:
/// "--effort <level>  Effort level for the current session\n      (low, medium, high, xhigh, max)". `None` quando o
/// texto não tem a lista ou ela traz um nome que não é nível.
fn parse_effort_levels(help: &str) -> Option<Vec<Effort>> {
    let (_, after) = help.split_once("--effort ")?;
    let mut lines = after.lines();
    let first = lines.next()?;
    // A explicação da opção vai até a próxima opção (linha que começa com "-") ou uma linha vazia.
    let continuation = lines.take_while(|line| !line.trim().is_empty() && !line.trim_start().starts_with('-'));
    let text = std::iter::once(first).chain(continuation).collect::<Vec<_>>().join(" ");
    let (_, options) = text.split_once('(')?;
    let (options, _) = options.split_once(')')?;
    let levels: Vec<Effort> = options.split(',').map(|option| Effort::from_key(option.trim())).collect::<Option<_>>()?;
    (!levels.is_empty()).then_some(levels)
}

/// Modelo novo numa CLI antiga ("Claude Code 2.1.284 does not support this model; version 2.1.290 or newer is required"):
/// o aviso vira uma frase no idioma em uso e diz como atualizar. Outros erros seguem como a CLI escreveu.
fn outdated_cli_message(error: &str) -> Option<String> {
    let required = error.split("version ").nth(1)?.split(" or newer").next()?.trim();
    let installed = error.split("Claude Code ").nth(1)?.split(" does not support").next()?.trim();
    if !error.contains("does not support this model") || required.is_empty() || installed.is_empty() {
        return None;
    }
    Some(match locale() {
        Locale::PtBr => format!(
            "Este modelo exige o {} {required} ou mais novo, e o instalado é o {installed}. Atualize com o comando claude update \
             (ou atualize o app Claude) e envie de novo.",
            CLAUDE_CODE.name
        ),
        Locale::En => format!(
            "This model requires {} {required} or newer, and the installed one is {installed}. Update with the claude update \
             command (or update the Claude app) and send again.",
            CLAUDE_CODE.name
        ),
    })
}

/// Ferramentas próprias do Claude Code que os agentes recebem: arquivos e terminal. Cada uso passa pelo hook do Orquestra.
const CLI_TOOLS: &str = "Bash,Read,Edit,Write,Glob,Grep";

/// Arquivos da chamada com ferramentas: o servidor MCP do Orquestra e o hook que submete as ferramentas do Claude Code.
struct ToolFiles {
    mcp_config: PathBuf,
    hook_settings: PathBuf,
}

/// Modo não interativo e isolado: sem sessão gravada e sem as configurações de usuário e de projeto (`--safe-mode` não
/// serve: ele desliga também o MCP do Orquestra). As instruções do agente substituem as do Claude Code. Com ferramentas,
/// o Claude Code não pergunta nada (`bypassPermissions`): quem decide cada uso é o hook do Orquestra, com a regra do modo
/// de permissão da conversa e a aprovação no chat.
fn arguments(request: &ChatRequest, system_file: Option<&Path>, tool_files: Option<&ToolFiles>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--no-session-persistence",
        // Nenhuma fonte de configuração: nada dos hooks, plugins, permissões e estilos do usuário nem do repositório. O
        // CLAUDE.md e a memória saem pelo ambiente (`ISOLATION_ENV`).
        "--setting-sources=",
        "--disable-slash-commands",
        "--strict-mcp-config",
        "--permission-prompts",
        "none",
        "--model",
        request.model.as_str(),
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    match tool_files {
        // Ferramentas do Orquestra, já aprovadas (a aprovação acontece no chat, dentro do servidor), e as do Claude Code,
        // decididas pelo hook.
        Some(files) => args.extend([
            "--mcp-config".into(),
            files.mcp_config.display().to_string(),
            "--allowedTools".into(),
            format!("mcp__{TOOL_SERVER_NAME}"),
            "--tools".into(),
            CLI_TOOLS.into(),
            "--settings".into(),
            files.hook_settings.display().to_string(),
            "--permission-mode".into(),
            "bypassPermissions".into(),
        ]),
        // Sem o servidor do Orquestra, nenhuma ferramenta (terminal, arquivos, web).
        None => args.extend(["--tools".into(), String::new()]),
    }
    if let Some(effort) = &request.effort {
        args.extend(["--effort".into(), effort.key().into()]);
    }
    // O Chrome do usuário pela extensão Claude in Chrome: só para quem testa visualmente; os demais nem o veem.
    args.push(if request.workspace.uses_browser { "--chrome" } else { "--no-chrome" }.into());
    // As ferramentas de arquivos do Claude Code só alcançam a pasta de trabalho e as indicadas aqui.
    for folder in &request.workspace.extra_folders {
        args.extend(["--add-dir".into(), folder.display().to_string()]);
    }
    match system_file {
        Some(file) => args.extend(["--system-prompt-file".into(), file.display().to_string()]),
        // Sem instruções do agente, nada do prompt de programação do Claude Code.
        None => args.extend(["--system-prompt".into(), String::new()]),
    }
    args
}

/// Servidor de ferramentas do Orquestra no formato do `--mcp-config`. O token fica no ambiente (`${...}` é expandido pela
/// CLI): o arquivo não guarda segredo.
/// Configuração que liga o hook do Orquestra a todas as ferramentas do Claude Code. O limite do hook é o das ferramentas:
/// a aprovação espera o usuário (e é recusada pelo Orquestra antes desse limite). A atribuição vazia tira a coautoria que o
/// Claude Code acrescenta por padrão aos commits e aos PRs (o prompt de sistema também a proíbe, para toda LLM).
fn hook_settings(hook_url: &str) -> Result<String, String> {
    let (program, arguments) = cli::hook_invocation(hook_url)?;
    let hook = json!([{ "matcher": "*", "hooks": [{ "type": "command", "command": format!("\"{program}\" {arguments}"), "timeout": TOOL_CALL_TIMEOUT_SECS }] }]);
    let events = cli::HOOK_EVENTS.into_iter().chain([cli::CLAUDE_FAILURE_HOOK_EVENT]);
    let hooks: serde_json::Map<String, Value> = events.map(|event| (event.to_string(), hook.clone())).collect();
    Ok(json!({ "hooks": hooks, "attribution": { "commit": "", "pr": "" }, "includeCoAuthoredBy": false }).to_string())
}

fn tool_server_config(tools: &ToolEndpoint) -> String {
    let authorization = format!("Bearer ${{{TOOL_TOKEN_ENV}}}");
    json!({ "mcpServers": { TOOL_SERVER_NAME: { "type": "http", "url": tools.url, "headers": { "Authorization": authorization } } } }).to_string()
}

/// Mensagem do usuário no formato de entrada `stream-json` (os blocos são os da Messages API).
fn user_message(parts: &[PromptPart]) -> Value {
    let content: Vec<Value> = parts
        .iter()
        .filter_map(|part| match part {
            PromptPart::Text(text) if text.trim().is_empty() => None,
            PromptPart::Text(text) => Some(json!({ "type": "text", "text": text })),
            PromptPart::Image { media_type, data } => {
                Some(json!({ "type": "image", "source": { "type": "base64", "media_type": media_type, "data": data.to_base64() } }))
            }
            PromptPart::Document { name, media_type, data } => Some(json!({
                "type": "document",
                "title": name,
                "source": { "type": "base64", "media_type": media_type, "data": data.to_base64() },
            })),
        })
        .collect();
    json!({ "type": "user", "message": { "role": "user", "content": content } })
}

/// Lê a saída linha a linha: os trechos de texto vão para a tela na hora; o resto fecha a resposta.
#[derive(Default)]
struct OutputReader {
    text: String,
    usage: TokenUsage,
    stop_reason: Option<String>,
    /// Erro relatado pela CLI (modelo indisponível, limite da assinatura, login vencido).
    error: Option<String>,
    /// Começou outro bloco de texto (depois de uma ferramenta, por exemplo): o próximo trecho vem num parágrafo novo.
    new_text_block: bool,
    /// Tokens de saída das mensagens já fechadas (a CLI conta cada volta do modelo à parte).
    closed_output_tokens: u64,
    /// Caracteres gerados na mensagem em andamento, para estimar os tokens até a contagem real chegar.
    open_output_chars: usize,
    /// Ferramenta em andamento: nome e a entrada que chega em pedaços de JSON.
    tool_call: Option<(String, String)>,
}

/// Caracteres por token na estimativa da mensagem em andamento.
const CHARS_PER_TOKEN: usize = 4;

/// A atividade de uma ferramenta do Claude Code pelo nome e pela entrada (nula enquanto a entrada ainda não chegou).
fn tool_activity(name: &str, input: &Value) -> ChatActivity {
    let field = |key: &str| input[key].as_str().unwrap_or_default();
    let file_name = |key: &str| Path::new(field(key)).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (kind, detail) = match name {
        "Read" => (ActivityKind::Reading, file_name("file_path")),
        "Write" | "Edit" | "MultiEdit" => (ActivityKind::Editing, file_name("file_path")),
        "NotebookEdit" => (ActivityKind::Editing, file_name("notebook_path")),
        "Bash" | "PowerShell" => (ActivityKind::Running, command_summary(field("command")).to_string()),
        "Grep" | "Glob" => (ActivityKind::Searching, field("pattern").to_string()),
        "WebFetch" => (ActivityKind::Browsing, field("url").to_string()),
        "WebSearch" => (ActivityKind::Browsing, field("query").to_string()),
        "Task" | "Agent" => (ActivityKind::Delegating, field("description").to_string()),
        "TodoWrite" => (ActivityKind::Thinking, String::new()),
        // mcp__servidor__ferramenta: só o nome da ferramenta.
        _ => (ActivityKind::Tool, name.rsplit("__").next().unwrap_or(name).to_string()),
    };
    ChatActivity::with_detail(kind, &detail)
}

impl OutputReader {
    fn apply(&mut self, line: &str, sink: &dyn TokenSink) {
        // Linhas que não são JSON (avisos da CLI) não fazem parte da resposta.
        let Ok(event) = serde_json::from_str::<Value>(line) else { return };
        match event["type"].as_str().unwrap_or_default() {
            "stream_event" => self.apply_stream_event(&event["event"], sink),
            // A mensagem completa repete o texto já recebido; só interessa quando traz um erro.
            "assistant" if event.get("error").is_some_and(|e| !e.is_null()) => {
                let text: String = event["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect();
                let code = event["error"].as_str().unwrap_or(tr("erro", "error"));
                self.error.get_or_insert(if text.is_empty() { code.to_string() } else { text });
            }
            "result" => {
                if event["is_error"].as_bool() == Some(true) {
                    let fallback = tr("a CLI informou um erro", "the CLI reported an error");
                    let detail = event["result"].as_str().filter(|r| !r.is_empty()).unwrap_or(fallback);
                    self.error.get_or_insert(detail.to_string());
                }
                if self.stop_reason.is_none() {
                    self.stop_reason = event["stop_reason"].as_str().map(str::to_string);
                }
            }
            // system (início), rate_limit_event e eventos futuros.
            _ => {}
        }
    }

    fn apply_stream_event(&mut self, event: &Value, sink: &dyn TokenSink) {
        match event["type"].as_str().unwrap_or_default() {
            // O contexto enviado inclui o que veio do cache e o que foi gravado nele.
            "message_start" => {
                let usage = &event["message"]["usage"];
                self.usage.input_tokens =
                    ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().filter_map(|field| usage[*field].as_u64()).sum();
                self.open_output_chars = 0;
                sink.activity(ChatActivity::new(ActivityKind::Thinking));
            }
            "content_block_start" => {
                let block = &event["content_block"];
                match block["type"].as_str().unwrap_or_default() {
                    "text" => {
                        self.new_text_block = !self.text.is_empty();
                        sink.activity(ChatActivity::new(ActivityKind::Writing));
                    }
                    "thinking" => sink.activity(ChatActivity::new(ActivityKind::Thinking)),
                    "tool_use" => {
                        let name = block["name"].as_str().unwrap_or_default().to_string();
                        sink.activity(tool_activity(&name, &Value::Null));
                        self.tool_call = Some((name, String::new()));
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some((name, input)) = self.tool_call.take() {
                    sink.activity(tool_activity(&name, &serde_json::from_str(&input).unwrap_or_default()));
                }
            }
            "content_block_delta" if event["delta"]["type"] != "text_delta" => {
                let delta = &event["delta"];
                let piece = delta["thinking"].as_str().or(delta["partial_json"].as_str()).unwrap_or_default();
                if let (Some((_, input)), Some(json)) = (self.tool_call.as_mut(), delta["partial_json"].as_str()) {
                    input.push_str(json);
                }
                self.count_output(piece, sink);
            }
            "content_block_delta" => {
                let text = event["delta"]["text"].as_str().unwrap_or_default();
                if text.is_empty() {
                    return;
                }
                self.count_output(text, sink);
                if std::mem::take(&mut self.new_text_block) {
                    sink.push("\n\n");
                    self.text.push_str("\n\n");
                }
                sink.push(text);
                self.text.push_str(text);
            }
            "message_delta" => {
                if let Some(reason) = event.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.stop_reason = Some(reason.to_string());
                }
                if let Some(output) = event.pointer("/usage/output_tokens").and_then(Value::as_u64) {
                    self.usage.output_tokens = output;
                    self.closed_output_tokens += output;
                    self.open_output_chars = 0;
                    sink.output_tokens(self.closed_output_tokens);
                }
            }
            _ => {}
        }
    }

    /// Soma o trecho gerado à estimativa da mensagem em andamento e avisa o total até aqui.
    fn count_output(&mut self, piece: &str, sink: &dyn TokenSink) {
        self.open_output_chars += piece.chars().count();
        sink.output_tokens(self.closed_output_tokens + (self.open_output_chars / CHARS_PER_TOKEN) as u64);
    }

    fn finish(self, end: RunEnd) -> Result<ChatOutcome, String> {
        let content = if self.text.is_empty() { Vec::new() } else { vec![ContentBlock::Text(self.text)] };
        let stderr = match end {
            RunEnd::Cancelled => return Ok(ChatOutcome::cancelled(content)),
            RunEnd::Exited { stderr } => stderr,
        };
        if let Some(error) = self.error {
            return Err(outdated_cli_message(&error).unwrap_or_else(|| format!("{}: {error}", CLAUDE_CODE.name)));
        }
        let stop_reason = match self.stop_reason.as_deref() {
            Some("max_tokens") | Some("model_context_window_exceeded") => StopReason::MaxTokens,
            Some("refusal") => {
                let refusal = tr("O Claude recusou o pedido pelas regras de segurança.", "Claude declined the request under its safety rules.");
                return Err(refusal.into());
            }
            Some(_) => StopReason::EndTurn,
            None => return Err(cli::exit_error(&CLAUDE_CODE, &stderr)),
        };
        Ok(ChatOutcome { stop_reason, content, usage: self.usage })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::application::ports::AgentWorkspace;
    use crate::application::ports::{Binary, PromptMessage};
    use crate::domain::conversation::Role;

    #[test]
    fn reads_the_effort_levels_from_the_help() {
        let help = "Options:\n  --effort <level>                      Effort level for the current session\n                                        (low, medium, high, xhigh, max, hyper)\n  --environment <id>   Create (cloud) session\n";
        assert_eq!(parse_effort_levels(help), Some(Effort::list(&["low", "medium", "high", "xhigh", "max", "hyper"])));
        let same_line = "  --effort <level>  Effort (low, high)\n  --model <m>  Model (sonnet, opus)\n";
        assert_eq!(parse_effort_levels(same_line), Some(Effort::list(&["low", "high"])));
        assert_eq!(parse_effort_levels("  --effort <level>  Effort level\n  --model <m>  Model (sonnet, opus)\n"), None, "a lista de outra opção não vale");
        assert_eq!(parse_effort_levels("  --effort <level>  (Low, High)\n"), None);
        assert_eq!(parse_effort_levels("sem a opção"), None);
    }

    #[test]
    fn models_start_with_the_known_levels_of_the_cli() {
        for model in ClaudeCodeProvider::new(&std::env::temp_dir().join("orquestra-testes")).state.models() {
            assert_eq!(model.effort_levels, Effort::list(&DEFAULT_EFFORT_LEVELS), "{}: o ultra é só do Codex", model.id);
        }
    }

    #[derive(Default)]
    struct Collect(Mutex<String>);
    impl TokenSink for Collect {
        fn push(&self, delta: &str) {
            self.0.lock().unwrap().push_str(delta);
        }
    }

    fn read(lines: &[&str], end: RunEnd) -> (Result<ChatOutcome, String>, String) {
        let sink = Collect::default();
        let mut reader = OutputReader::default();
        for line in lines {
            reader.apply(line, &sink);
        }
        (reader.finish(end), sink.0.into_inner().unwrap())
    }

    fn exited() -> RunEnd {
        RunEnd::Exited { stderr: String::new() }
    }

    /// Guarda o andamento avisado: as atividades e a última contagem de tokens.
    #[derive(Default)]
    struct Progress {
        activities: Mutex<Vec<ChatActivity>>,
        tokens: Mutex<Vec<u64>>,
    }
    impl TokenSink for Progress {
        fn push(&self, _: &str) {}
        fn activity(&self, activity: ChatActivity) {
            self.activities.lock().unwrap().push(activity);
        }
        fn output_tokens(&self, tokens: u64) {
            self.tokens.lock().unwrap().push(tokens);
        }
    }

    #[test]
    fn reports_what_the_model_is_doing_and_the_output_tokens_so_far() {
        let sink = Progress::default();
        let mut reader = OutputReader::default();
        for line in [
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"usage":{"input_tokens":2}}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","name":"Read"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"file_path\":\"C:/app/src/"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"Rodape.tsx\"}"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_stop","index":0}}"#,
            r#"{"type":"stream_event","event":{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":40}}}"#,
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"usage":{"input_tokens":3}}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Pronto, ajustei."}}}"#,
        ] {
            reader.apply(line, &sink);
        }
        let kinds: Vec<_> = sink.activities.lock().unwrap().iter().map(|a| (a.kind, a.detail.clone())).collect();
        assert_eq!(
            kinds,
            [
                (ActivityKind::Thinking, None),
                (ActivityKind::Reading, None),
                (ActivityKind::Reading, Some("Rodape.tsx".into())),
                (ActivityKind::Thinking, None),
                (ActivityKind::Writing, None),
            ]
        );
        // 40 da primeira volta, mais a estimativa do texto em andamento (16 caracteres, 4 tokens).
        assert_eq!(sink.tokens.lock().unwrap().last(), Some(&44));
    }

    #[test]
    fn reads_who_is_signed_in_from_the_auth_status() {
        let status = json!({ "loggedIn": true, "email": "ana@exemplo.com", "subscriptionType": "max", "orgName": "Ana" });
        assert_eq!(account_of(&status), ProviderAccount { email: Some("ana@exemplo.com".into()), plan: Some("max".into()) });
        assert_eq!(account_of(&json!({ "loggedIn": true, "email": " " })), ProviderAccount::default());
    }

    #[test]
    fn names_the_command_and_the_tool_of_mcp_servers() {
        let bash = tool_activity("Bash", &json!({ "command": "npm test\nnpm run lint" }));
        assert_eq!((bash.kind, bash.detail.as_deref()), (ActivityKind::Running, Some("npm test")));
        let mcp = tool_activity("mcp__orquestra__gitlab_list_merge_requests", &Value::Null);
        assert_eq!((mcp.kind, mcp.detail.as_deref()), (ActivityKind::Tool, Some("gitlab_list_merge_requests")));
    }

    /// Linhas reais do Claude Code 2.1 (resumidas).
    #[test]
    fn streams_text_and_reads_usage_from_the_cli_events() {
        let (outcome, streamed) = read(
            &[
                r#"{"type":"system","subtype":"init","model":"claude-haiku-5-5"}"#,
                r#"{"type":"stream_event","event":{"type":"message_start","message":{"usage":{"input_tokens":2,"cache_creation_input_tokens":2267,"cache_read_input_tokens":10}}}}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ABACAXI; "}}}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"vermelha."}}}"#,
                r#"{"type":"stream_event","event":{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":19}}}"#,
                r#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ABACAXI; vermelha."}]}}"#,
                r#"{"type":"rate_limit_event"}"#,
                r#"{"type":"result","subtype":"success","is_error":false,"result":"ABACAXI; vermelha.","stop_reason":"end_turn"}"#,
            ],
            exited(),
        );
        let outcome = outcome.unwrap();
        assert_eq!(streamed, "ABACAXI; vermelha.");
        assert_eq!(outcome.content, [ContentBlock::Text("ABACAXI; vermelha.".into())]);
        assert_eq!(outcome.stop_reason, StopReason::EndTurn);
        assert_eq!(outcome.usage, TokenUsage { input_tokens: 2279, output_tokens: 19 });
    }

    /// Com ferramentas, a resposta tem vários turnos: os textos de cada um não se colam.
    #[test]
    fn text_after_a_tool_call_starts_a_new_paragraph() {
        let block = |text: &str| {
            [
                r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#.to_string(),
                format!(r#"{{"type":"stream_event","event":{{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"{text}"}}}}}}"#),
            ]
        };
        let mut lines: Vec<String> = block("Vou buscar.").into();
        lines.push(r#"{"type":"stream_event","event":{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","name":"mcp__orquestra__x"}}}"#.into());
        lines.extend(block("Achei."));
        lines.push(r#"{"type":"result","stop_reason":"end_turn"}"#.into());
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (outcome, streamed) = read(&lines, exited());
        assert_eq!(streamed, "Vou buscar.\n\nAchei.");
        assert_eq!(outcome.unwrap().content, [ContentBlock::Text("Vou buscar.\n\nAchei.".into())]);
    }

    #[test]
    fn errors_reported_by_the_cli_become_the_reply_error() {
        let (outcome, streamed) = read(
            &[
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"There's an issue with the selected model (claude-x)."}]},"error":"model_not_found"}"#,
                r#"{"type":"result","is_error":true,"result":"There's an issue with the selected model (claude-x).","stop_reason":"stop_sequence"}"#,
            ],
            RunEnd::Exited { stderr: "[claude-code:unrecognized_model]".into() },
        );
        assert_eq!(outcome.unwrap_err(), "Claude Code: There's an issue with the selected model (claude-x).");
        assert!(streamed.is_empty());

        let (silent, _) = read(&["não é json"], RunEnd::Exited { stderr: "aviso\nError: login expirado\n".into() });
        assert_eq!(silent.unwrap_err(), "Claude Code terminou com erro: Error: login expirado");
    }

    #[test]
    fn a_model_newer_than_the_cli_asks_for_an_update() {
        let error = "API Error: 400 Claude Code 2.1.284 does not support this model; version 2.1.290 or newer is required. Run 'claude update', \
                     or update the Claude desktop app, then try again.";
        let (outcome, _) = read(
            &[&format!(r#"{{"type":"result","is_error":true,"result":"{error}","stop_reason":"stop_sequence"}}"#)],
            RunEnd::Exited { stderr: String::new() },
        );
        assert_eq!(
            outcome.unwrap_err(),
            "Este modelo exige o Claude Code 2.1.290 ou mais novo, e o instalado é o 2.1.284. Atualize com o comando claude update \
             (ou atualize o app Claude) e envie de novo."
        );
        assert_eq!(outdated_cli_message("API Error: 500 internal"), None);
        let in_english = crate::domain::locale::with_locale(Locale::En, || outdated_cli_message(error)).unwrap();
        assert!(in_english.starts_with("This model requires Claude Code 2.1.290 or newer, and the installed one is 2.1.284."), "{in_english}");
    }

    #[test]
    fn cancelling_keeps_the_text_received_so_far() {
        let (outcome, _) = read(
            &[r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Começo"}}}"#],
            RunEnd::Cancelled,
        );
        let outcome = outcome.unwrap();
        assert_eq!(outcome.stop_reason, StopReason::Cancelled);
        assert_eq!(outcome.content, [ContentBlock::Text("Começo".into())]);
    }

    #[test]
    fn arguments_isolate_the_cli_and_pass_model_effort_and_instructions() {
        let request = ChatRequest {
            model: "claude-opus-5-5".into(),
            system_prompt: Some("Você é o Planejador.".into()),
            messages: vec![PromptMessage::text(Role::User, "oi")],
            tools: None,
            effort: Some(Effort::low()),
            workspace: AgentWorkspace::default(),
        };
        let args = arguments(&request, Some(Path::new("C:/tmp/instrucoes.md")), None);
        let joined = args.join(" ");
        for expected in [
            "--setting-sources=",
            "--disable-slash-commands",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--model claude-opus-5-5",
            "--effort low",
            "--system-prompt-file C:/tmp/instrucoes.md",
        ] {
            assert!(joined.contains(expected), "faltou {expected}: {joined}");
        }
        assert!(!joined.contains("--safe-mode"), "o modo seguro desliga também o servidor de ferramentas");
        assert!(!joined.contains("--mcp-config"));
        let tools = args.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(args[tools + 1], "", "nenhuma ferramenta própria do Claude Code");

        let files = ToolFiles { mcp_config: PathBuf::from("C:/tmp/ferramentas.json"), hook_settings: PathBuf::from("C:/tmp/hooks.json") };
        let with_tools = arguments(&request, None, Some(&files)).join(" ");
        for expected in [
            "--mcp-config C:/tmp/ferramentas.json --allowedTools mcp__orquestra",
            "--tools Bash,Read,Edit,Write,Glob,Grep",
            "--settings C:/tmp/hooks.json",
            "--permission-mode bypassPermissions",
        ] {
            assert!(with_tools.contains(expected), "faltou {expected}: {with_tools}");
        }

        assert!(args.contains(&"--no-chrome".to_string()), "o Chrome só para quem testa visualmente");
        let browser = AgentWorkspace { uses_browser: true, ..AgentWorkspace::default() };
        let tester = arguments(&ChatRequest { workspace: browser, ..request.clone() }, None, Some(&files));
        assert!(tester.contains(&"--chrome".to_string()) && !tester.contains(&"--no-chrome".to_string()));

        let without = arguments(&ChatRequest { effort: None, ..request }, None, None);
        assert!(!without.contains(&"--effort".to_string()));
        let prompt = without.iter().position(|a| a == "--system-prompt").unwrap();
        assert_eq!(without[prompt + 1], "");
    }

    #[test]
    fn user_message_carries_text_images_and_pdfs_as_api_blocks() {
        let png = Binary(Arc::from(&b"png"[..]));
        let pdf = Binary(Arc::from(&b"%PDF"[..]));
        let message = user_message(&[
            PromptPart::Image { media_type: "image/png".into(), data: png },
            PromptPart::Document { name: "a.pdf".into(), media_type: "application/pdf".into(), data: pdf },
            PromptPart::Text("resuma".into()),
            PromptPart::Text("  ".into()),
        ]);
        assert_eq!(message["type"], "user");
        let content = message["message"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 3, "texto vazio sai");
        assert_eq!(content[0], json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "cG5n" } }));
        assert_eq!((content[1]["type"].as_str(), content[1]["title"].as_str()), (Some("document"), Some("a.pdf")));
        assert_eq!(content[2], json!({ "type": "text", "text": "resuma" }));
    }

    #[test]
    fn the_tool_config_points_to_the_server_without_the_token() {
        let endpoint = ToolEndpoint { url: "http://127.0.0.1:9/mcp".into(), hook_url: "http://127.0.0.1:9/hook".into(), token: "segredo".into() };
        let config: Value = serde_json::from_str(&tool_server_config(&endpoint)).unwrap();
        let server = &config["mcpServers"]["orquestra"];
        assert_eq!((server["type"].as_str(), server["url"].as_str()), (Some("http"), Some("http://127.0.0.1:9/mcp")));
        assert_eq!(server["headers"]["Authorization"], "Bearer ${ORQUESTRA_MCP_TOKEN}");
    }

    #[test]
    fn every_tool_event_goes_to_the_orquestra_hook() {
        let settings: Value = serde_json::from_str(&hook_settings("http://127.0.0.1:9/hook").unwrap()).unwrap();
        for event in cli::HOOK_EVENTS.into_iter().chain([cli::CLAUDE_FAILURE_HOOK_EVENT]) {
            let hook = &settings["hooks"][event][0];
            assert_eq!(hook["matcher"], "*");
            let command = hook["hooks"][0]["command"].as_str().unwrap();
            assert!(command.starts_with('"') && command.ends_with("\" hook http://127.0.0.1:9/hook"), "{command}");
            assert_eq!(hook["hooks"][0]["timeout"], TOOL_CALL_TIMEOUT_SECS);
        }
        assert_eq!(settings["attribution"], json!({ "commit": "", "pr": "" }), "sem coautoria nos commits e nos PRs");
        assert_eq!(settings["includeCoAuthoredBy"], false);
    }

    #[test]
    fn haiku_is_the_utility_model() {
        assert_eq!(ClaudeCodeProvider::new(&std::env::temp_dir().join("orquestra-testes")).utility_model("claude-opus-5-5").as_deref(), Some("claude-haiku-5-5"));
    }
}
