//! Adaptador de entrada: o hook que o Claude Code e o Codex chamam antes e depois de cada ferramenta própria (arquivos,
//! terminal, git). O mesmo executável do núcleo roda como hook (`orquestra-core hook <url>`): repassa o pedido da CLI ao
//! servidor local, que traduz aqui o formato das CLIs (os dois seguem o mesmo esquema de hooks) e pede a decisão à
//! central de ferramentas.
use std::io::Read;
use std::time::Duration;

use serde_json::{json, Value};

use crate::application::ports::{TOOL_CALL_TIMEOUT_SECS, TOOL_SERVER_NAME, TOOL_TOKEN_ENV};
use crate::application::tool_hub::{CliToolCall, CliVerdict, ToolHub, ToolHubError};
use crate::domain::locale::tr;
use crate::domain::tools::{classify_command, command_summary, PreviewFormat, ToolAccess, ToolFamily, ToolPreview};

const PRE_TOOL_USE: &str = "PreToolUse";
/// Quanto o hook espera o núcleo: menos que o limite que a CLI dá ao hook, para a recusa chegar antes de ela desistir
/// (um hook que não responde deixa a ferramenta rodar).
const CLIENT_TIMEOUT: Duration = Duration::from_secs(TOOL_CALL_TIMEOUT_SECS - 60);
const UNREACHABLE_PT_BR: &str = "O Orquestra não respondeu ao pedido de aprovação: a ação foi bloqueada.";
const UNREACHABLE_EN: &str = "Orquestra did not answer the approval request: the action was blocked.";
/// Fim do endereço do hook nas respostas em inglês (`.../hook/en`). O hook roda num processo à parte, sem as preferências
/// do núcleo: é pelo endereço que ele sabe em que idioma escrever o aviso de quando o núcleo não responde.
pub const ENGLISH_HOOK_SUFFIX: &str = "/en";
/// Tamanho máximo do conteúdo mostrado no chat (o comando inteiro ou o diff).
const MAX_PREVIEW_CHARS: usize = 30_000;

/// Roda como hook da CLI: lê o pedido no stdin, pergunta ao núcleo e escreve a decisão no stdout. Sem resposta do
/// núcleo, um pedido de antes da ferramenta é recusado.
pub async fn run_hook_command(url: &str) {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let token = std::env::var(TOOL_TOKEN_ENV).unwrap_or_default();
    let reply = async {
        let client = reqwest::Client::builder().timeout(CLIENT_TIMEOUT).build().ok()?;
        let response = client.post(url).bearer_auth(token).header("content-type", "application/json").body(input.clone()).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        response.text().await.ok()
    };
    match reply.await {
        Some(output) => print!("{output}"),
        None if is_pre_tool_use(&input) => print!("{}", deny(unreachable_message(url))),
        None => {}
    }
}

/// O aviso do hook quando o núcleo não responde, no idioma que o endereço indica.
fn unreachable_message(url: &str) -> &'static str {
    if url.trim_end_matches('/').ends_with(ENGLISH_HOOK_SUFFIX) { UNREACHABLE_EN } else { UNREACHABLE_PT_BR }
}

fn is_pre_tool_use(input: &str) -> bool {
    serde_json::from_str::<Value>(input).is_ok_and(|payload| payload["hook_event_name"] == PRE_TOOL_USE)
}

/// Um pedido do hook. Devolve o que a CLI deve ler no stdout do hook (`None` = segue normalmente).
pub async fn handle(hub: &ToolHub, token: &str, payload: &Value) -> Result<Option<Value>, ToolHubError> {
    let id = payload["tool_use_id"].as_str().unwrap_or_default();
    match payload["hook_event_name"].as_str().unwrap_or_default() {
        PRE_TOOL_USE => {
            let Some(call) = tool_call(payload) else { return Ok(None) };
            match hub.review_cli_call(token, call).await? {
                CliVerdict::Allow => Ok(None),
                CliVerdict::Refuse(reason) => Ok(Some(deny(reason))),
            }
        }
        "PostToolUse" => {
            hub.finish_cli_call(token, id, failure(&payload["tool_response"]));
            Ok(None)
        }
        "PostToolUseFailure" => {
            let error = payload["error"].as_str().map(excerpt).unwrap_or_else(|| tr("A ferramenta falhou.", "The tool failed.").into());
            hub.finish_cli_call(token, id, Some(error));
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// Ferramentas do Chrome do usuário (extensão Claude in Chrome), ligadas só no Testador com Claude.
const BROWSER_TOOL_PREFIX: &str = "mcp__claude-in-chrome__";
/// As que só leem o navegador (ou escolhem qual Chrome usar); as demais (navegar, clicar, digitar, rodar script) agem nele e
/// seguem a regra do modo.
const BROWSER_READ_ACTIONS: [&str; 8] = [
    "tabs_context_mcp",
    "read_page",
    "get_page_text",
    "find",
    "read_console_messages",
    "read_network_requests",
    "list_connected_browsers",
    "select_browser",
];

/// Recusa no formato das duas CLIs: o motivo vai ao agente.
fn deny(reason: &str) -> Value {
    json!({ "hookSpecificOutput": { "hookEventName": PRE_TOOL_USE, "permissionDecision": "deny", "permissionDecisionReason": reason } })
}

/// A ferramenta pedida, nos nomes do Claude Code (`Bash`, `Read`, `Edit`...) e do Codex (`Bash`, `apply_patch`). As do
/// servidor MCP do Orquestra (`mcp__orquestra__...`) ficam de fora: a central decide sobre elas na própria chamada.
fn tool_call(payload: &Value) -> Option<CliToolCall> {
    let tool = payload["tool_name"].as_str()?.to_string();
    if tool.starts_with(&format!("mcp__{TOOL_SERVER_NAME}")) {
        return None;
    }
    let input = &payload["tool_input"];
    let cwd = payload["cwd"].as_str().unwrap_or_default();
    let path = |key: &str| relative(input[key].as_str().unwrap_or_default(), cwd);
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    let (family, access, preview) = match tool.as_str() {
        "Read" | "LS" | "NotebookRead" => {
            let target = if input["file_path"].is_string() { path("file_path") } else { path("path") };
            (ToolFamily::Files, ToolAccess::Read, preview(target, None, PreviewFormat::Text))
        }
        "Glob" | "Grep" => {
            let place = input["path"].as_str().map(|p| format!(" {} {}", tr("em", "in"), relative(p, cwd))).unwrap_or_default();
            (ToolFamily::Files, ToolAccess::Read, preview(format!("{}{place}", text("pattern")), None, PreviewFormat::Text))
        }
        "Edit" => {
            let diff = file_diff(&path("file_path"), &[(text("old_string"), text("new_string"))]);
            (ToolFamily::Files, ToolAccess::Edit, preview(path("file_path"), Some(diff), PreviewFormat::Diff))
        }
        "MultiEdit" => {
            let edits: Vec<(String, String)> = input["edits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|edit| (edit["old_string"].as_str().unwrap_or_default().into(), edit["new_string"].as_str().unwrap_or_default().into()))
                .collect();
            let diff = file_diff(&path("file_path"), &edits);
            (ToolFamily::Files, ToolAccess::Edit, preview(path("file_path"), Some(diff), PreviewFormat::Diff))
        }
        "Write" => {
            let diff = file_diff(&path("file_path"), &[(String::new(), text("content"))]);
            (ToolFamily::Files, ToolAccess::Edit, preview(path("file_path"), Some(diff), PreviewFormat::Diff))
        }
        "NotebookEdit" => (ToolFamily::Files, ToolAccess::Edit, preview(path("notebook_path"), Some(text("new_source")), PreviewFormat::Text)),
        "apply_patch" => {
            let patch = text("command");
            let files: Vec<String> = patch
                .lines()
                .filter_map(|line| ["*** Update File: ", "*** Add File: ", "*** Delete File: "].iter().find_map(|mark| line.strip_prefix(mark)))
                .map(|file| relative(file.trim(), cwd))
                .collect();
            (ToolFamily::Files, ToolAccess::Edit, preview(files.join(", "), Some(patch), PreviewFormat::Diff))
        }
        "Bash" => {
            let command = text("command");
            let (family, access) = classify_command(&command);
            let summary = command_summary(&command).to_string();
            (family, access, preview(summary, Some(command), PreviewFormat::Command))
        }
        other if other.starts_with(BROWSER_TOOL_PREFIX) => {
            let action = &other[BROWSER_TOOL_PREFIX.len()..];
            let access = if BROWSER_READ_ACTIONS.contains(&action) { ToolAccess::Read } else { ToolAccess::Command };
            let target = input["url"].as_str().or(input["action"].as_str()).or(input["query"].as_str()).unwrap_or_default();
            let summary = if target.is_empty() { action.to_string() } else { format!("{action} {target}") };
            let content = serde_json::to_string_pretty(input).unwrap_or_default();
            (ToolFamily::Browser, access, preview(summary, Some(content), PreviewFormat::Text))
        }
        // Ferramenta que o Orquestra não conhece: conta como comando e segue a regra do modo.
        other => {
            let content = serde_json::to_string_pretty(input).unwrap_or_default();
            (ToolFamily::Terminal, ToolAccess::Command, preview(other.to_string(), Some(content), PreviewFormat::Text))
        }
    };
    let id = payload["tool_use_id"].as_str().map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    Some(CliToolCall { id, tool, family, access, arguments: input.clone(), preview })
}

fn preview(summary: String, content: Option<String>, format: PreviewFormat) -> ToolPreview {
    let summary: String = summary.chars().take(200).collect();
    let content = content.map(|content| match content.char_indices().nth(MAX_PREVIEW_CHARS) {
        Some((cut, _)) => format!("{}\n… ({})", &content[..cut], tr("cortado", "cut")),
        None => content,
    });
    ToolPreview { summary, content, format }
}

/// Diff simples de uma edição: o trecho antigo sai e o novo entra (um arquivo novo só tem linhas que entram).
fn file_diff(file: &str, edits: &[(String, String)]) -> String {
    let mut diff = format!("--- {file}\n+++ {file}\n");
    for (old, new) in edits {
        diff.push_str("@@\n");
        old.lines().for_each(|line| diff.push_str(&format!("-{line}\n")));
        new.lines().for_each(|line| diff.push_str(&format!("+{line}\n")));
    }
    diff
}

/// Caminho relativo à pasta de trabalho, quando está dentro dela.
fn relative(path: &str, cwd: &str) -> String {
    let normalize = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_string();
    let (file, base) = (normalize(path), normalize(cwd));
    if base.is_empty() {
        return file;
    }
    match file.get(..base.len()) {
        Some(prefix) if prefix.eq_ignore_ascii_case(&base) && file[base.len()..].starts_with('/') => file[base.len() + 1..].to_string(),
        _ => file,
    }
}

/// Falha de uma ferramenta que terminou: o Codex manda `Exit code: N` no início da saída; o Claude Code avisa as falhas
/// num evento próprio e marca o comando interrompido.
fn failure(response: &Value) -> Option<String> {
    if let Some(output) = response.as_str() {
        let code = output.strip_prefix("Exit code: ")?.lines().next()?.trim().parse::<i64>().ok()?;
        return (code != 0).then(|| excerpt(output));
    }
    (response["interrupted"] == true).then(|| tr("O comando foi interrompido.", "The command was interrupted.").to_string())
}

fn excerpt(text: &str) -> String {
    text.chars().take(500).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(tool: &str, input: Value) -> Value {
        json!({ "hook_event_name": PRE_TOOL_USE, "tool_name": tool, "tool_input": input, "tool_use_id": "t1", "cwd": "C:\\repo" })
    }

    #[test]
    fn commands_reads_and_edits_are_classified_with_a_readable_preview() {
        let call = tool_call(&payload("Bash", json!({ "command": "git status" }))).unwrap();
        assert_eq!((call.family, call.access, call.preview.summary.as_str()), (ToolFamily::Git, ToolAccess::Read, "git status"));
        let call = tool_call(&payload("Bash", json!({ "command": "npm test\nnpm run lint" }))).unwrap();
        assert_eq!((call.family, call.access), (ToolFamily::Terminal, ToolAccess::Command));
        assert_eq!((call.preview.summary.as_str(), call.preview.content.as_deref()), ("npm test", Some("npm test\nnpm run lint")));

        let call = tool_call(&payload("Bash", json!({ "command": "cd \"C:/repo\" && cat a.txt" }))).unwrap();
        assert_eq!((call.access, call.preview.summary.as_str()), (ToolAccess::Read, "cat a.txt"));
        assert_eq!(call.preview.content.as_deref(), Some("cd \"C:/repo\" && cat a.txt"), "o comando inteiro no conteúdo");

        let call = tool_call(&payload("Read", json!({ "file_path": "C:/repo/src/main.rs" }))).unwrap();
        assert_eq!((call.access, call.preview.summary.as_str()), (ToolAccess::Read, "src/main.rs"));

        let call = tool_call(&payload("Edit", json!({ "file_path": "c:\\repo\\a.txt", "old_string": "ola", "new_string": "ola\nmundo" }))).unwrap();
        assert_eq!((call.family, call.access, call.preview.format), (ToolFamily::Files, ToolAccess::Edit, PreviewFormat::Diff));
        assert_eq!(call.preview.content.as_deref(), Some("--- a.txt\n+++ a.txt\n@@\n-ola\n+ola\n+mundo\n"));

        let patch = "*** Begin Patch\n*** Update File: a.txt\n@@\n+mundo\n*** Add File: C:/repo/b.txt\n+oi\n*** End Patch";
        let call = tool_call(&payload("apply_patch", json!({ "command": patch }))).unwrap();
        assert_eq!((call.access, call.preview.summary.as_str()), (ToolAccess::Edit, "a.txt, b.txt"));

        let call = tool_call(&payload("WebFetch", json!({ "url": "https://x" }))).unwrap();
        assert_eq!((call.family, call.access), (ToolFamily::Terminal, ToolAccess::Command), "desconhecida segue a regra de comando");
        assert!(tool_call(&payload("mcp__orquestra__gitlab_get_file", json!({}))).is_none(), "a central decide na chamada MCP");

        let call = tool_call(&payload("mcp__claude-in-chrome__read_page", json!({ "tabId": 1 }))).unwrap();
        assert_eq!((call.family, call.access), (ToolFamily::Browser, ToolAccess::Read));
        let call = tool_call(&payload("mcp__claude-in-chrome__navigate", json!({ "url": "http://localhost:5173" }))).unwrap();
        assert_eq!((call.family, call.access, call.preview.summary.as_str()), (ToolFamily::Browser, ToolAccess::Command, "navigate http://localhost:5173"));
    }

    #[test]
    fn failures_come_from_the_exit_code_or_the_interruption() {
        assert_eq!(failure(&json!("Exit code: 0\nWall time: 0 seconds\nOutput:\nok")), None);
        assert!(failure(&json!("Exit code: 1\nOutput:\nerro")).unwrap().contains("erro"));
        assert_eq!(failure(&json!({ "stdout": "ok", "interrupted": false })), None);
        assert!(failure(&json!({ "stdout": "", "interrupted": true })).is_some());
    }

    #[test]
    fn a_denial_uses_the_hook_format_of_both_clis() {
        let output = deny("não");
        assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(output["hookSpecificOutput"]["permissionDecisionReason"], "não");
        assert!(is_pre_tool_use(r#"{"hook_event_name":"PreToolUse"}"#) && !is_pre_tool_use(r#"{"hook_event_name":"PostToolUse"}"#));
    }

    #[test]
    fn the_hook_address_tells_the_language_of_its_own_warning() {
        assert_eq!(unreachable_message("http://127.0.0.1:1/hook"), UNREACHABLE_PT_BR);
        assert_eq!(unreachable_message(&format!("http://127.0.0.1:1/hook{ENGLISH_HOOK_SUFFIX}")), UNREACHABLE_EN);
    }

    #[test]
    fn previews_and_failures_speak_english() {
        use crate::domain::locale::{with_locale, Locale};
        let call = with_locale(Locale::En, || tool_call(&payload("Grep", json!({ "pattern": "fn main", "path": "C:/repo/src" }))).unwrap());
        assert_eq!(call.preview.summary, "fn main in src");
        let interrupted = with_locale(Locale::En, || failure(&json!({ "stdout": "", "interrupted": true })));
        assert_eq!(interrupted.as_deref(), Some("The command was interrupted."));
    }
}
