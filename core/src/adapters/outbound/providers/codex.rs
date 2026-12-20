//! GPT pela CLI do Codex, logada com a conta do ChatGPT do usuário (sem chave de API nem créditos).
//! Cada resposta roda `codex exec --json`: o pedido entra pelo stdin e a resposta chega por mensagem inteira
//! (`item.completed`), não trecho a trecho.
//!
//! O Codex roda com uma pasta própria do Orquestra (`CODEX_HOME`) e por isso com um login próprio: na pasta padrão ele
//! juntaria a todo pedido o AGENTS.md global do usuário, que não tem opção para desligar (nem instruindo o modelo a
//! ignorá-lo, nos testes de 10/12). Copiar o login da pasta padrão não serve: a renovação do token derrubaria o outro.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

use super::cli::{self, CliAccount, CliProgram, CliProviderState, PromptPart, RunEnd, RunFolder};
use crate::application::ports::{
    ActivityKind, CancelSignal, ChatActivity, ChatOutcome, ChatRequest, ContentBlock, LlmProvider, SignIn, StopReason, TokenSink, TokenUsage, TOOL_CALL_TIMEOUT_SECS,
    TOOL_SERVER_NAME, TOOL_TOKEN_ENV,
};
use crate::domain::attachment::AttachmentKind;
use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::provider::{first_model_in_families, models_in_families, ModelInfo, ProviderAccount, ProviderInfo};
use crate::domain::tools::command_summary;

/// Id persistido em conversas e agentes desde a versão com a API da OpenAI: não renomear.
pub const PROVIDER_ID: &str = "openai";
/// Até a primeira leitura de `codex debug models`: os modelos da lista do Codex em 10/12/2026, com janela de contexto
/// e níveis de raciocínio. Depois valem os que a CLI informa.
const DEFAULT_MODELS: [(&str, u64, &[&str]); 6] = [
    ("gpt-6.1-terra", 500_000, WITH_ULTRA),
    ("gpt-6.1-sol", 500_000, WITH_ULTRA),
    ("gpt-6-astra", 272_000, WITH_ULTRA),
    ("gpt-6-sol", 272_000, WITH_ULTRA),
    ("gpt-6-luna", 272_000, WITHOUT_ULTRA),
    ("gpt-5.6-luna", 272_000, WITHOUT_ULTRA),
];
const WITH_ULTRA: &[&str] = &["low", "medium", "high", "xhigh", "max", "ultra"];
const WITHOUT_ULTRA: &[&str] = &["low", "medium", "high", "xhigh", "max"];
/// Para títulos e tarefas curtas: a linha Luna, a mais leve.
const UTILITY_FAMILIES: &[&str] = &["GPT Luna"];
/// O Codex oferece as próprias ferramentas (terminal, arquivos); o pedido roda numa pasta vazia, então elas não têm o que
/// fazer. As do Orquestra (as das integrações conectadas) chegam pelo servidor MCP, quando a resposta as recebe.
const NO_TOOLS_NOTE_PT_BR: &str = "Não há arquivos nem terminal neste ambiente: responda só com texto.";
const NO_TOOLS_NOTE_EN: &str = "There are no files or terminal in this environment: reply with text only.";
const ORQUESTRA_TOOLS_NOTE_PT_BR: &str = "O terminal e os arquivos estão numa pasta de trabalho do Orquestra; cada comando e cada \
edição passa pela regra do Orquestra e pode esperar a aprovação do usuário. Se uma ação for recusada, não insista: siga sem ela. \
Para as integrações conectadas ao Orquestra, use as ferramentas do servidor orquestra quando o pedido precisar delas.";
const ORQUESTRA_TOOLS_NOTE_EN: &str = "The terminal and the files are in an Orquestra working folder; every command and every \
edit goes through the Orquestra rule and may wait for the user's approval. If an action is declined, do not insist: carry on without it. \
For the integrations connected to Orquestra, use the tools of the orquestra server when the request needs them.";
/// Pasta do Codex dentro da pasta de dados do Orquestra.
const CODEX_HOME_FOLDER: &str = "codex";
/// Login do Codex dentro da pasta dele.
const AUTH_FILE: &str = "auth.json";

static CODEX: CliProgram = CliProgram {
    name: "Codex",
    command: "codex",
    // Instalador do Codex para Windows (o do npm fica no PATH).
    known_locations: &[("LOCALAPPDATA", "Programs/OpenAI/Codex/bin/codex.exe")],
};

pub struct CodexProvider {
    state: CliProviderState,
    /// `CODEX_HOME` das chamadas: o login e a configuração do Codex só do Orquestra.
    home: PathBuf,
}

impl CodexProvider {
    pub fn new(data_dir: &Path) -> Self {
        let models = DEFAULT_MODELS.iter().map(|(id, context, levels)| model_info(id, Some(*context), Effort::list(levels))).collect();
        let home = data_dir.join(CODEX_HOME_FOLDER);
        if let Err(error) = std::fs::create_dir_all(&home) {
            eprintln!("[orquestra-core] pasta do Codex não criada ({}): {error}", home.display());
        }
        Self { state: CliProviderState::new(&CODEX, PROVIDER_ID, "GPT / Codex", "OpenAI", models), home }
    }

    fn env(&self) -> [(&'static str, &OsStr); 1] {
        [("CODEX_HOME", self.home.as_os_str())]
    }
}

#[async_trait]
impl LlmProvider for CodexProvider {
    fn id(&self) -> &str {
        self.state.id()
    }

    fn info(&self) -> ProviderInfo {
        self.state.info()
    }

    /// Imagens e texto; o Codex não lê PDF.
    fn accepts_attachment(&self, kind: AttachmentKind) -> bool {
        kind != AttachmentKind::Pdf
    }

    fn utility_model(&self, conversation_model: &str) -> Option<String> {
        first_model_in_families(&self.state.models(), UTILITY_FAMILIES).or_else(|| Some(conversation_model.to_string()))
    }

    fn utility_models(&self) -> Vec<String> {
        models_in_families(&self.state.models(), UTILITY_FAMILIES)
    }

    async fn refresh(&self) -> Result<(), String> {
        let account = self.state.verify(|program| check_login(program, self.env(), &self.home)).await;
        let Some(program) = account.program.filter(|_| account.status.is_usable()) else { return Ok(()) };
        let output = cli::run_quick(&program, &["debug", "models"], &self.env()).await?;
        let models = parse_models(&output.stdout).ok_or_else(|| match locale() {
            Locale::PtBr => format!("A lista de modelos do {} não é a esperada.", CODEX.name),
            Locale::En => format!("The {} model list is not the expected one.", CODEX.name),
        })?;
        self.state.replace_models(models);
        Ok(())
    }

    async fn stream_chat(&self, request: ChatRequest, sink: &dyn TokenSink, cancel: &CancelSignal) -> Result<ChatOutcome, String> {
        let program = self.state.usable_program()?;
        let run = RunFolder::create()?;
        let (prompt, images) = prompt_and_images(&cli::prompt_parts(&request.messages), &run)?;
        let instructions = run.write("instrucoes.md", instructions(request.system_prompt.as_deref(), request.tools.is_some()).as_bytes())?;
        let args = arguments(&request, &instructions, &images)?;

        let mut env: Vec<(&str, &OsStr)> = self.env().to_vec();
        if let Some(tools) = &request.tools {
            env.push((TOOL_TOKEN_ENV, OsStr::new(&tools.token)));
        }
        env.extend(cli::workspace_env(&request.workspace));
        let working_dir = cli::working_dir(&request.workspace, &run);

        let mut reader = OutputReader::default();
        let end = cli::run_streaming(&program, &args, &env, &working_dir, prompt.into_bytes(), cancel, |line| reader.apply(line, sink)).await?;
        reader.finish(end)
    }

    /// Login com a conta do ChatGPT na pasta do Orquestra (abre o navegador). Com uma conta já logada, troca por outra;
    /// se o login for cancelado, a atual continua.
    async fn sign_in(&self, cancel: &CancelSignal) -> Result<SignIn, String> {
        let program = self.state.installed_program()?;
        cli::sign_in(&CODEX, &program, &["login"], &self.env(), cancel).await
    }
}

/// `codex login status` diz como a CLI está logada ("Logged in using ChatGPT"); quem é vem do `auth.json`.
async fn check_login(program: PathBuf, env: [(&'static str, &OsStr); 1], home: &Path) -> CliAccount {
    let output = match cli::run_quick(&program, &["login", "status"], &env).await {
        Ok(output) => output,
        Err(error) => return CliAccount::check_failed(program, error),
    };
    let text = format!("{}\n{}", output.stdout, output.stderr);
    if !output.success || !text.contains("Logged in") {
        return CliAccount::needs_sign_in(program, sign_in_hint);
    }
    let auth = std::fs::read_to_string(home.join(AUTH_FILE)).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
    CliAccount::ready_as(program, auth.as_ref().map(account_of).unwrap_or_default())
}

/// Quem está logado: o `codex login status` não diz, mas o token de identidade do login com o ChatGPT (`id_token`, um
/// JWT no `auth.json`) traz o e-mail e o plano. Só lê; nada no arquivo muda.
fn account_of(auth: &Value) -> ProviderAccount {
    let claims = auth["tokens"]["id_token"]
        .as_str()
        .and_then(|token| token.split('.').nth(1))
        .and_then(|payload| URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or(Value::Null);
    let text = |value: &Value| value.as_str().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    ProviderAccount { email: text(&claims["email"]), plan: text(&claims["https://api.openai.com/auth"]["chatgpt_plan_type"]) }
}

/// Aviso de login do Codex, no idioma em uso.
fn sign_in_hint() -> &'static str {
    tr(
        "Entre com a sua conta do ChatGPT. O Orquestra usa um login próprio do Codex, separado do terminal.",
        "Sign in with your ChatGPT account. Orquestra uses its own Codex sign-in, separate from the terminal.",
    )
}

/// Os modelos que o Codex mostra na lista (`visibility: list`), com janela de contexto e níveis de raciocínio.
fn parse_models(json: &str) -> Option<Vec<ModelInfo>> {
    let value: Value = serde_json::from_str(json.trim()).ok()?;
    let models = value["models"].as_array()?;
    Some(
        models
            .iter()
            .filter(|model| model["visibility"] == "list")
            .filter_map(|model| {
                let id = model["slug"].as_str()?;
                // Todos os níveis que a CLI informar, inclusive os que o Orquestra ainda não conhece.
                let levels: Vec<(Effort, Option<String>)> = model["supported_reasoning_levels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|level| {
                        let effort = level["effort"].as_str().and_then(Effort::from_key)?;
                        Some((effort, level["description"].as_str().map(str::to_string)))
                    })
                    .collect();
                let descriptions = levels.iter().filter_map(|(effort, text)| Some((effort.clone(), text.clone()?))).collect();
                let efforts = levels.into_iter().map(|(effort, _)| effort).collect();
                Some(model_info(id, model["context_window"].as_u64(), efforts).with_effort_descriptions(descriptions))
            })
            .collect(),
    )
}

/// "gpt-6.1-terra" → "GPT-6.1 Terra", família "GPT Terra", versão "6.1". Outros ids ficam como vêm.
fn model_info(id: &str, context_window: Option<u64>, effort_levels: Vec<Effort>) -> ModelInfo {
    let Some(rest) = id.strip_prefix("gpt-") else { return ModelInfo::new(id, id).with_limits(context_window, effort_levels) };
    let (versions, words): (Vec<&str>, Vec<&str>) = rest.split('-').partition(|part| part.starts_with(|c: char| c.is_ascii_digit()));
    let words: Vec<String> = words.iter().map(|word| capitalized(word)).collect();
    let version = versions.join(" ");
    let family = std::iter::once("GPT".to_string()).chain(words.iter().cloned()).collect::<Vec<_>>().join(" ");
    let name = format!("GPT-{version} {}", words.join(" ")).trim_end().to_string();
    ModelInfo::in_family(id, &name, &family, &version).with_limits(context_window, effort_levels)
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// As instruções do agente substituem as instruções-base do Codex (que são de agente de programação).
fn instructions(system_prompt: Option<&str>, with_tools: bool) -> String {
    let note =
        if with_tools { tr(ORQUESTRA_TOOLS_NOTE_PT_BR, ORQUESTRA_TOOLS_NOTE_EN) } else { tr(NO_TOOLS_NOTE_PT_BR, NO_TOOLS_NOTE_EN) };
    match system_prompt.filter(|prompt| !prompt.trim().is_empty()) {
        Some(prompt) => format!("{prompt}\n\n{note}"),
        None => note.to_string(),
    }
}

/// Texto do pedido e arquivos de imagem: as imagens vão por `--image`, e o texto marca onde cada uma apareceu.
fn prompt_and_images(parts: &[PromptPart], run: &RunFolder) -> Result<(String, Vec<PathBuf>), String> {
    let mut prompt = String::new();
    let mut images = Vec::new();
    for part in parts {
        match part {
            PromptPart::Text(text) => prompt.push_str(text),
            PromptPart::Image { media_type, data } => {
                let number = images.len() + 1;
                images.push(run.write(&format!("imagem-{number}.{}", image_extension(media_type)), &data.0)?);
                prompt.push_str(&match locale() {
                    Locale::PtBr => format!("[imagem {number} anexada]"),
                    Locale::En => format!("[image {number} attached]"),
                });
            }
            // O seletor de anexos já não oferece PDF ao Codex; um PDF antigo do histórico fica só citado.
            PromptPart::Document { name, .. } => prompt.push_str(&match locale() {
                Locale::PtBr => format!("[documento {name} anexado, que o Codex não consegue ler]"),
                Locale::En => format!("[document {name} attached, which Codex cannot read]"),
            }),
        }
    }
    Ok((prompt, images))
}

fn image_extension(media_type: &str) -> &str {
    match media_type {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "png",
    }
}

/// Modo não interativo e isolado: sem sessão gravada e sem a configuração e as regras locais do usuário. Sem ferramentas,
/// só leitura. Com ferramentas, o Codex não pergunta nada nem usa o sandbox dele (que no Windows barra até `git status`):
/// quem decide cada comando e cada edição é o hook do Orquestra, com a regra do modo de permissão da conversa e a
/// aprovação no chat. As imagens vêm antes das outras opções (`--image` aceita vários valores).
fn arguments(request: &ChatRequest, instructions: &Path, images: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut args = vec!["exec".to_string()];
    for image in images {
        args.extend(["--image".into(), image.display().to_string()]);
    }
    args.extend(["--json", "--skip-git-repo-check", "--ephemeral", "--ignore-user-config", "--ignore-rules"].map(String::from));
    match &request.tools {
        // Os hooks passados aqui não estão na lista de confiança do Codex; os do repositório continuam fora
        // (`--ignore-user-config`).
        Some(_) => args.extend(["--dangerously-bypass-hook-trust", "--sandbox", "danger-full-access"].map(String::from)),
        None => args.extend(["--sandbox", "read-only"].map(String::from)),
    }
    args.push("--model".into());
    args.push(request.model.clone());
    if let Some(effort) = &request.effort {
        args.extend(["-c".into(), format!("model_reasoning_effort={}", toml_string(effort.key()))]);
    }
    args.extend(["-c".into(), format!("model_instructions_file={}", toml_string(&instructions.display().to_string()))]);
    // Ferramentas do Orquestra, já aprovadas: a aprovação do usuário acontece no chat, dentro do servidor. O token vem
    // pela variável de ambiente, fora da linha de comando.
    if let Some(tools) = &request.tools {
        let server = format!("mcp_servers.{TOOL_SERVER_NAME}");
        for setting in [
            format!("{server}.url={}", toml_string(&tools.url)),
            format!("{server}.bearer_token_env_var={}", toml_string(TOOL_TOKEN_ENV)),
            format!("{server}.default_tools_approval_mode={}", toml_string("approve")),
            format!("{server}.tool_timeout_sec={TOOL_CALL_TIMEOUT_SECS}"),
            format!("approval_policy={}", toml_string("never")),
        ] {
            args.extend(["-c".into(), setting]);
        }
        let hook = hook_setting(&tools.hook_url)?;
        for event in cli::HOOK_EVENTS {
            args.extend(["-c".into(), format!("hooks.{event}={hook}")]);
        }
    }
    // O pedido vem pelo stdin.
    args.push("-".into());
    Ok(args)
}

/// Hook do Orquestra para todas as ferramentas, em TOML. No Windows o Codex roda o hook pelo PowerShell
/// (`commandWindows`), onde um executável entre aspas precisa do `&`.
fn hook_setting(hook_url: &str) -> Result<String, String> {
    let (program, arguments) = cli::hook_invocation(hook_url)?;
    let quoted = format!("'{}'", program.replace('\'', "''"));
    let unix = toml_string(&format!("{quoted} {arguments}"));
    let windows = toml_string(&format!("& {quoted} {arguments}"));
    Ok(format!("[{{matcher=\"*\",hooks=[{{type=\"command\",command={unix},commandWindows={windows},timeout={TOOL_CALL_TIMEOUT_SECS}}}]}}]"))
}

/// Texto como string TOML (o escape do JSON também vale em TOML).
fn toml_string(text: &str) -> String {
    Value::String(text.to_string()).to_string()
}

/// A atividade de um item que o Codex começou (comando, edição, ferramenta MCP, busca na web).
fn item_activity(item: &Value) -> ChatActivity {
    let field = |key: &str| item[key].as_str().unwrap_or_default();
    match field("type") {
        "command_execution" => ChatActivity::with_detail(ActivityKind::Running, command_summary(field("command"))),
        "file_change" => {
            let path = item["changes"][0]["path"].as_str().unwrap_or_default();
            let file_name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ChatActivity::with_detail(ActivityKind::Editing, &file_name)
        }
        "mcp_tool_call" => ChatActivity::with_detail(ActivityKind::Tool, field("tool")),
        "web_search" => ChatActivity::with_detail(ActivityKind::Browsing, field("query")),
        "agent_message" => ChatActivity::new(ActivityKind::Writing),
        _ => ChatActivity::new(ActivityKind::Thinking),
    }
}

/// Lê os eventos do `codex exec --json`.
#[derive(Default)]
struct OutputReader {
    text: String,
    usage: TokenUsage,
    completed: bool,
    /// Primeiro erro relatado. Só vale se a resposta não terminar: o Codex também relata falhas passageiras (como uma
    /// reconexão) que ele mesmo contorna.
    error: Option<String>,
}

impl OutputReader {
    fn apply(&mut self, line: &str, sink: &dyn TokenSink) {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return };
        match event["type"].as_str().unwrap_or_default() {
            "turn.started" => sink.activity(ChatActivity::new(ActivityKind::Thinking)),
            "item.started" => sink.activity(item_activity(&event["item"])),
            // Terminada uma ferramenta, o modelo volta a pensar no próximo passo.
            "item.completed" if event["item"]["type"] != "agent_message" => sink.activity(ChatActivity::new(ActivityKind::Thinking)),
            "item.completed" => {
                sink.activity(ChatActivity::new(ActivityKind::Writing));
                let text = event["item"]["text"].as_str().unwrap_or_default();
                let separator = if self.text.is_empty() || text.is_empty() { "" } else { "\n\n" };
                let piece = format!("{separator}{text}");
                sink.push(&piece);
                self.text.push_str(&piece);
            }
            "error" => _ = self.error.get_or_insert(api_error_detail(event["message"].as_str().unwrap_or_default())),
            "turn.failed" => _ = self.error.get_or_insert(api_error_detail(event["error"]["message"].as_str().unwrap_or_default())),
            "turn.completed" => {
                let usage = &event["usage"];
                self.usage = TokenUsage {
                    input_tokens: usage["input_tokens"].as_u64().unwrap_or_default(),
                    output_tokens: usage["output_tokens"].as_u64().unwrap_or_default(),
                };
                self.completed = true;
            }
            // thread.started, turn.started, raciocínio e avisos (item "error" que não interrompe a resposta).
            _ => {}
        }
    }

    fn finish(self, end: RunEnd) -> Result<ChatOutcome, String> {
        let content = if self.text.is_empty() { Vec::new() } else { vec![ContentBlock::Text(self.text)] };
        let stderr = match end {
            RunEnd::Cancelled => return Ok(ChatOutcome::cancelled(content)),
            RunEnd::Exited { stderr } => stderr,
        };
        if self.completed {
            return Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content, usage: self.usage });
        }
        match self.error.filter(|e| !e.is_empty()) {
            Some(error) => Err(format!("{}: {error}", CODEX.name)),
            None => Err(cli::exit_error(&CODEX, &stderr)),
        }
    }
}

/// Os erros da API chegam como JSON dentro da mensagem: fica só o texto do erro.
fn api_error_detail(message: &str) -> String {
    serde_json::from_str::<Value>(message)
        .ok()
        .and_then(|value| value.pointer("/error/message").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| message.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::application::ports::AgentWorkspace;
    use crate::application::ports::{Binary, PromptMessage, ToolEndpoint};
    use crate::domain::conversation::Role;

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

    /// Linhas reais do codex-cli 0.159.
    #[test]
    fn reads_who_is_signed_in_from_the_identity_token() {
        let claims = serde_json::json!({ "email": "ana@exemplo.com", "https://api.openai.com/auth": { "chatgpt_plan_type": "plus" } });
        let token = format!("cabecalho.{}.assinatura", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let account = account_of(&serde_json::json!({ "auth_mode": "chatgpt", "tokens": { "id_token": token } }));
        assert_eq!(account, ProviderAccount { email: Some("ana@exemplo.com".into()), plan: Some("plus".into()) });
        assert_eq!(account_of(&serde_json::json!({ "OPENAI_API_KEY": "sk" })), ProviderAccount::default(), "login por chave não tem token");
    }

    #[test]
    fn names_the_command_and_the_edited_file_of_the_items() {
        let command = item_activity(&serde_json::json!({ "type": "command_execution", "command": "cargo test" }));
        assert_eq!((command.kind, command.detail.as_deref()), (ActivityKind::Running, Some("cargo test")));
        let edit = item_activity(&serde_json::json!({ "type": "file_change", "changes": [{ "path": "/app/src/main.rs", "kind": "update" }] }));
        assert_eq!((edit.kind, edit.detail.as_deref()), (ActivityKind::Editing, Some("main.rs")));
        assert_eq!(item_activity(&serde_json::json!({ "type": "reasoning" })).kind, ActivityKind::Thinking);
    }

    #[test]
    fn reads_the_reply_and_usage_from_the_cli_events() {
        let (outcome, streamed) = read(
            &[
                r#"{"type":"thread.started","thread_id":"01a2"}"#,
                r#"{"type":"turn.started"}"#,
                r#"{"type":"item.completed","item":{"id":"item_0","type":"reasoning","text":"pensando"}}"#,
                r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Primeira parte."}}"#,
                r#"{"type":"item.completed","item":{"id":"item_2","type":"agent_message","text":"Segunda parte."}}"#,
                r#"{"type":"turn.completed","usage":{"input_tokens":18492,"cached_input_tokens":3000,"output_tokens":7,"reasoning_output_tokens":0}}"#,
            ],
            exited(),
        );
        let outcome = outcome.unwrap();
        assert_eq!(streamed, "Primeira parte.\n\nSegunda parte.");
        assert_eq!(outcome.content, [ContentBlock::Text("Primeira parte.\n\nSegunda parte.".into())]);
        assert_eq!(outcome.usage, TokenUsage { input_tokens: 18492, output_tokens: 7 });
    }

    #[test]
    fn api_errors_inside_the_events_become_a_readable_error() {
        let (outcome, _) = read(
            &[
                r#"{"type":"item.completed","item":{"id":"item_0","type":"error","message":"Model metadata for `gpt-x` not found."}}"#,
                r#"{"type":"error","message":"{\"type\":\"error\",\"status\":400,\"error\":{\"type\":\"invalid_request_error\",\"message\":\"The 'gpt-x' model is not supported when using Codex with a ChatGPT account.\"}}"}"#,
                r#"{"type":"turn.failed","error":{"message":"outra"}}"#,
            ],
            exited(),
        );
        assert_eq!(outcome.unwrap_err(), "Codex: The 'gpt-x' model is not supported when using Codex with a ChatGPT account.");

        let (silent, _) = read(&[], RunEnd::Exited { stderr: "Error: not logged in\n".into() });
        assert_eq!(silent.unwrap_err(), "Codex terminou com erro: Error: not logged in");
    }

    #[test]
    fn a_passing_error_does_not_fail_a_reply_that_completes() {
        let (outcome, _) = read(
            &[
                r#"{"type":"error","message":"Reconnecting... 1/5"}"#,
                r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"ok"}}"#,
                r#"{"type":"turn.completed","usage":{"input_tokens":10,"output_tokens":1}}"#,
            ],
            exited(),
        );
        assert_eq!(outcome.unwrap().content, [ContentBlock::Text("ok".into())]);
    }

    #[test]
    fn reads_listed_models_with_context_and_effort_levels() {
        let models = parse_models(
            r#"{"models":[
                {"slug":"gpt-6.1-terra","visibility":"list","context_window":500000,
                 "supported_reasoning_levels":[{"effort":"low"},{"effort":"max"},{"effort":"ultra"},
                     {"effort":"hyper","description":"Beyond ultra"},{"effort":"Bad Level"}]},
                {"slug":"codex-auto-review","visibility":"hide","context_window":272000,"supported_reasoning_levels":[]}
            ]}"#,
        )
        .unwrap();
        assert_eq!(models.len(), 1, "os escondidos ficam de fora");
        let terra = &models[0];
        assert_eq!((terra.name.as_str(), terra.family.as_str(), terra.version.as_str()), ("GPT-6.1 Terra", "GPT Terra", "6.1"));
        assert_eq!(terra.context_window, Some(500_000));
        assert_eq!(terra.effort_levels, Effort::list(&["low", "max", "ultra", "hyper"]), "níveis novos entram; nomes inválidos não");
        assert_eq!(terra.effort_descriptions, [(Effort::from_key("hyper").unwrap(), "Beyond ultra".to_string())]);
        assert!(parse_models("erro").is_none());
    }

    #[test]
    fn arguments_isolate_the_cli_and_put_images_first() {
        let request = ChatRequest {
            model: "gpt-6-luna".into(),
            system_prompt: None,
            messages: vec![PromptMessage::text(Role::User, "oi")],
            tools: None,
            effort: Some(Effort::low()),
            workspace: AgentWorkspace::default(),
        };
        let args = arguments(&request, Path::new(r"C:\tmp\instrucoes.md"), &[PathBuf::from("a.png")]).unwrap();
        assert_eq!(args[..3], ["exec", "--image", "a.png"]);
        let joined = args.join(" ");
        for expected in [
            "--ephemeral",
            "--ignore-user-config",
            "--sandbox read-only",
            "--model gpt-6-luna",
            r#"model_reasoning_effort="low""#,
            r#"model_instructions_file="C:\\tmp\\instrucoes.md""#,
        ] {
            assert!(joined.contains(expected), "faltou {expected}: {joined}");
        }
        assert_eq!(args.last().map(String::as_str), Some("-"), "pedido pelo stdin");
        assert!(!joined.contains("mcp_servers"), "sem ferramentas, sem servidor");

        let token = "segredo-da-resposta";
        let endpoint = ToolEndpoint { url: "http://127.0.0.1:9/mcp".into(), hook_url: "http://127.0.0.1:9/hook".into(), token: token.into() };
        let with_tools = ChatRequest { tools: Some(endpoint), ..request };
        let joined = arguments(&with_tools, Path::new("i.md"), &[]).unwrap().join(" ");
        for expected in [
            r#"mcp_servers.orquestra.url="http://127.0.0.1:9/mcp""#,
            r#"mcp_servers.orquestra.bearer_token_env_var="ORQUESTRA_MCP_TOKEN""#,
            r#"mcp_servers.orquestra.default_tools_approval_mode="approve""#,
            "mcp_servers.orquestra.tool_timeout_sec=3600",
            r#"approval_policy="never""#,
            "--dangerously-bypass-hook-trust --sandbox danger-full-access",
            "hooks.PreToolUse=[{matcher=\"*\",hooks=[{type=\"command\",command=\"'",
            "hooks.PostToolUse=",
            "' hook http://127.0.0.1:9/hook\",commandWindows=\"& '",
        ] {
            assert!(joined.contains(expected), "faltou {expected}: {joined}");
        }
        assert!(!joined.contains(token), "o token vai pelo ambiente, não pela linha de comando");
        assert!(!joined.contains("PostToolUseFailure"), "o Codex recusa o evento que só o Claude Code tem");
        assert!(!joined.contains("read-only"));
    }

    #[test]
    fn instructions_always_say_which_tools_exist() {
        assert!(instructions(Some("Você é o Revisor."), false).starts_with("Você é o Revisor.\n\n"));
        assert_eq!(instructions(Some("  "), false), NO_TOOLS_NOTE_PT_BR);
        assert!(instructions(None, true).contains("servidor orquestra"));
        let in_english = crate::domain::locale::with_locale(Locale::En, || (instructions(None, false), instructions(None, true)));
        assert_eq!(in_english.0, NO_TOOLS_NOTE_EN);
        assert!(in_english.1.contains("orquestra server"));
    }

    #[test]
    fn images_become_files_and_the_text_marks_where_they_were() {
        let run = RunFolder::create().unwrap();
        let png = Binary(Arc::from(&b"png"[..]));
        let (prompt, images) = prompt_and_images(
            &[PromptPart::Text("veja ".into()), PromptPart::Image { media_type: "image/jpeg".into(), data: png }, PromptPart::Text(" e diga".into())],
            &run,
        )
        .unwrap();
        assert_eq!(prompt, "veja [imagem 1 anexada] e diga");
        assert!(images[0].ends_with("imagem-1.jpg") && images[0].is_file());
    }

    #[test]
    fn luna_is_the_utility_model_and_pdfs_are_refused() {
        let provider = CodexProvider::new(&std::env::temp_dir().join("orquestra-testes"));
        assert_eq!(provider.utility_model("gpt-6.1-sol").as_deref(), Some("gpt-6-luna"));
        assert!(!provider.accepts_attachment(AttachmentKind::Pdf));
        assert!(provider.accepts_attachment(AttachmentKind::Image));
    }
}
