//! Servidores MCP personalizados: cadastro, validação e leitura do bloco `mcpServers` (formato do Claude Code e do Claude
//! Desktop). As ferramentas deles vão a todos os agentes; o que o servidor marca como só leitura roda direto e o resto segue
//! o modo de permissão da conversa, como os comandos.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domain::locale::{locale, tr, Locale};
use crate::domain::tools::ToolAccess;

/// Prefixos das integrações embutidas e das ferramentas do próprio Orquestra: um servidor personalizado não pode usá-los
/// (o nome oferecido seria ambíguo).
const RESERVED_PREFIXES: [&str; 4] = ["gitlab", "github", "youtrack", "orquestra"];
/// O nome oferecido às CLIs é `mcp__orquestra__{prefixo}_{ferramenta}` e os provedores limitam o nome a 64 caracteres.
const PREFIX_MAX_CHARS: usize = 12;
/// Prefixo quando o nome não tem letras nem números.
const FALLBACK_PREFIX: &str = "mcp";
pub const NAME_MAX_CHARS: usize = 40;

/// Servidor cadastrado, sem os valores das variáveis e cabeçalhos (eles ficam no cofre do sistema).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub id: String,
    pub name: String,
    /// Começo do nome das ferramentas (`{prefixo}_{ferramenta}`), fixado no cadastro: renomear o servidor não muda o nome
    /// das ferramentas que os agentes já viram.
    pub prefix: String,
    pub enabled: bool,
    pub transport: McpTransport,
    /// Acesso escolhido pelo usuário por ferramenta, quando difere do que o servidor marca.
    #[serde(default)]
    pub tool_access: BTreeMap<String, ToolAccess>,
}

/// Como o Orquestra fala com o servidor. Variáveis e cabeçalhos guardam só os nomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum McpTransport {
    /// Programa local que fala MCP pela entrada e saída padrão.
    Stdio { command: String, args: Vec<String>, env: Vec<String> },
    /// Servidor HTTP no transporte streamable.
    Http { url: String, headers: Vec<String> },
}

impl McpTransport {
    /// Nomes das variáveis (stdio) ou dos cabeçalhos (HTTP), que têm valor no cofre.
    pub fn secret_names(&self) -> &[String] {
        match self {
            McpTransport::Stdio { env, .. } => env,
            McpTransport::Http { headers, .. } => headers,
        }
    }

    /// Tipo do segredo no nome da entrada do cofre.
    pub fn secret_kind(&self) -> &'static str {
        match self {
            McpTransport::Stdio { .. } => "env",
            McpTransport::Http { .. } => "header",
        }
    }
}

/// Variável ou cabeçalho vindo da tela. `value` vazio (`None`) ao editar = manter o valor guardado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretEntry {
    pub name: String,
    pub value: Option<String>,
}

/// Transporte como a tela o envia, com os valores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum McpTransportDraft {
    Stdio { command: String, args: Vec<String>, env: Vec<SecretEntry> },
    Http { url: String, headers: Vec<SecretEntry> },
}

impl McpTransportDraft {
    fn entries(&self) -> &[SecretEntry] {
        match self {
            McpTransportDraft::Stdio { env, .. } => env,
            McpTransportDraft::Http { headers, .. } => headers,
        }
    }
}

/// Servidor novo (sem `id`) ou editado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerDraft {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub transport: McpTransportDraft,
}

/// Cadastro validado: o servidor a gravar e os valores a guardar no cofre (nome da variável ou cabeçalho, valor).
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedServer {
    pub server: McpServer,
    /// Só os valores informados; os ausentes mantêm o que já está no cofre.
    pub secrets: Vec<(String, String)>,
}

/// Valida o cadastro contra os servidores que já existem. `previous` é a versão atual do servidor editado.
pub fn validate_draft(draft: McpServerDraft, others: &[McpServer], previous: Option<&McpServer>) -> Result<ValidatedServer, String> {
    let name = draft.name.trim().to_string();
    if name.is_empty() {
        return Err(tr("Dê um nome ao servidor.", "Give the server a name.").into());
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(match locale() {
            Locale::PtBr => format!("O nome pode ter até {NAME_MAX_CHARS} caracteres."),
            Locale::En => format!("The name can have up to {NAME_MAX_CHARS} characters."),
        });
    }
    if others.iter().any(|other| other.name.to_lowercase() == name.to_lowercase()) {
        return Err(match locale() {
            Locale::PtBr => format!("Já existe um servidor chamado \"{name}\"."),
            Locale::En => format!("There is already a server called \"{name}\"."),
        });
    }

    let entries = draft.transport.entries();
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry_name = entry.name.trim();
        let valid = match &draft.transport {
            McpTransportDraft::Stdio { .. } => is_env_name(entry_name),
            McpTransportDraft::Http { .. } => is_header_name(entry_name),
        };
        if !valid {
            return Err(match (&draft.transport, locale()) {
                (McpTransportDraft::Stdio { .. }, Locale::PtBr) => {
                    format!("\"{entry_name}\" não é um nome de variável válido (letras, números e _, sem começar por número).")
                }
                (McpTransportDraft::Stdio { .. }, Locale::En) => {
                    format!("\"{entry_name}\" is not a valid variable name (letters, digits and _, not starting with a digit).")
                }
                (McpTransportDraft::Http { .. }, Locale::PtBr) => format!("\"{entry_name}\" não é um nome de cabeçalho válido."),
                (McpTransportDraft::Http { .. }, Locale::En) => format!("\"{entry_name}\" is not a valid header name."),
            });
        }
        if names.iter().any(|known| known.eq_ignore_ascii_case(entry_name)) {
            return Err(match locale() {
                Locale::PtBr => format!("\"{entry_name}\" aparece mais de uma vez."),
                Locale::En => format!("\"{entry_name}\" appears more than once."),
            });
        }
        // Sem valor só dá para manter o que já está guardado: o mesmo nome, no mesmo tipo de transporte.
        if entry.value.is_none() && !kept_secret(previous, &draft.transport, entry_name) {
            return Err(match locale() {
                Locale::PtBr => format!("Informe o valor de \"{entry_name}\"."),
                Locale::En => format!("Enter the value of \"{entry_name}\"."),
            });
        }
        names.push(entry_name.to_string());
    }
    let secrets = entries.iter().filter_map(|e| e.value.clone().map(|value| (e.name.trim().to_string(), value))).collect();

    let transport = match draft.transport {
        McpTransportDraft::Stdio { command, args, .. } => {
            let command = command.trim().to_string();
            if command.is_empty() {
                return Err(tr("Informe o comando que inicia o servidor.", "Enter the command that starts the server.").into());
            }
            McpTransport::Stdio { command, args: args.into_iter().filter(|a| !a.trim().is_empty()).collect(), env: names }
        }
        McpTransportDraft::Http { url, .. } => {
            let url = url.trim().trim_end_matches('/').to_string();
            if !is_http_url(&url) {
                return Err(tr(
                    "Informe o endereço do servidor, começando por http:// ou https://.",
                    "Enter the server address, starting with http:// or https://.",
                )
                .into());
            }
            McpTransport::Http { url, headers: names }
        }
    };

    let server = match previous {
        Some(previous) => McpServer { name, transport, ..previous.clone() },
        None => {
            let taken: Vec<&str> = others.iter().map(|o| o.prefix.as_str()).collect();
            McpServer {
                id: uuid::Uuid::new_v4().to_string(),
                prefix: unique_prefix(&name, &taken),
                name,
                enabled: true,
                transport,
                tool_access: BTreeMap::new(),
            }
        }
    };
    Ok(ValidatedServer { server, secrets })
}

/// O servidor anterior tem esse segredo guardado (mesmo tipo de transporte e mesmo nome).
fn kept_secret(previous: Option<&McpServer>, transport: &McpTransportDraft, name: &str) -> bool {
    let Some(previous) = previous else { return false };
    let same_kind = matches!(
        (&previous.transport, transport),
        (McpTransport::Stdio { .. }, McpTransportDraft::Stdio { .. }) | (McpTransport::Http { .. }, McpTransportDraft::Http { .. })
    );
    // Cabeçalhos HTTP não diferenciam maiúsculas; variáveis de ambiente no Windows também não.
    same_kind && previous.transport.secret_names().iter().any(|known| known.eq_ignore_ascii_case(name))
}

fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Caracteres de token do HTTP (RFC 9110).
fn is_header_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
}

fn is_http_url(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/') && !rest.contains(char::is_whitespace))
}

/// Prefixo das ferramentas a partir do nome: só letras e números em minúsculas (o `_` separa prefixo e ferramenta), sem
/// repetir o de outro servidor nem o das integrações.
pub fn unique_prefix(name: &str, taken: &[&str]) -> String {
    let mut base: String =
        name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).take(PREFIX_MAX_CHARS).collect();
    if base.is_empty() {
        base = FALLBACK_PREFIX.to_string();
    }
    let is_free = |candidate: &str| !taken.contains(&candidate) && !RESERVED_PREFIXES.contains(&candidate);
    if is_free(&base) {
        return base;
    }
    (2..)
        .map(|n| {
            let suffix = n.to_string();
            let head: String = base.chars().take(PREFIX_MAX_CHARS - suffix.len()).collect();
            format!("{head}{suffix}")
        })
        .find(|candidate| is_free(candidate))
        .expect("sempre há um número livre")
}

/// Acesso de uma ferramenta: a escolha do usuário ou, sem ela, o que o servidor marca (só leitura roda direto; o resto
/// segue o modo da conversa, como um comando).
pub fn tool_access(server: &McpServer, tool: &str, read_only_hint: bool) -> ToolAccess {
    server.tool_access.get(tool).copied().unwrap_or_else(|| default_tool_access(read_only_hint))
}

pub fn default_tool_access(read_only_hint: bool) -> ToolAccess {
    if read_only_hint {
        ToolAccess::Read
    } else {
        ToolAccess::Command
    }
}

/// O usuário só escolhe entre leitura e ação (que segue o modo, como um comando).
pub fn is_choosable_access(access: ToolAccess) -> bool {
    matches!(access, ToolAccess::Read | ToolAccess::Command)
}

/// Lê servidores no formato do Claude Code e do Claude Desktop (`{"mcpServers": {...}}`), do VS Code (`{"servers": {...}}`),
/// o mapa sozinho (`{"nome": {...}}`) ou um servidor só (`{"command": ...}`). Valores de variáveis e cabeçalhos vêm junto.
pub fn parse_server_list(text: &str) -> Result<Vec<McpServerDraft>, String> {
    let value: Value = serde_json::from_str(text.trim()).map_err(|error| match locale() {
        Locale::PtBr => format!("O texto não é um JSON válido ({error})."),
        Locale::En => format!("The text is not valid JSON ({error})."),
    })?;
    let Value::Object(root) = value else {
        return Err(tr("Esperava um objeto JSON com os servidores.", "Expected a JSON object with the servers.").into());
    };
    let map = match (root.get("mcpServers"), root.get("servers")) {
        (Some(Value::Object(servers)), _) | (None, Some(Value::Object(servers))) => servers.clone(),
        _ if looks_like_server(&root) => Map::from_iter([(tr("Servidor", "Server").to_string(), Value::Object(root.clone()))]),
        _ => root,
    };
    if map.is_empty() {
        return Err(tr("Nenhum servidor no texto.", "No server in the text.").into());
    }
    map.into_iter().map(|(name, entry)| parse_server(&name, &entry)).collect()
}

fn looks_like_server(object: &Map<String, Value>) -> bool {
    object.contains_key("command") || object.contains_key("url")
}

fn parse_server(name: &str, entry: &Value) -> Result<McpServerDraft, String> {
    let invalid = |reason: &str| match locale() {
        Locale::PtBr => format!("Servidor \"{name}\": {reason}"),
        Locale::En => format!("Server \"{name}\": {reason}"),
    };
    let Value::Object(entry) = entry else {
        return Err(invalid(tr("esperava um objeto.", "expected an object.")));
    };
    let kind = entry.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind == "sse" {
        return Err(invalid(tr(
            "o transporte SSE antigo não é suportado; use o endereço HTTP streamable do servidor.",
            "the legacy SSE transport is not supported; use the server's streamable HTTP address.",
        )));
    }
    let transport = if let Some(command) = entry.get("command") {
        let command = command.as_str().ok_or_else(|| invalid(tr("\"command\" deve ser texto.", "\"command\" must be text.")))?;
        let args = string_list(entry.get("args"))
            .ok_or_else(|| invalid(tr("\"args\" deve ser uma lista de textos.", "\"args\" must be a list of texts.")))?;
        let env = string_map(entry.get("env"))
            .ok_or_else(|| invalid(tr("\"env\" deve ser um objeto de textos.", "\"env\" must be an object of texts.")))?;
        McpTransportDraft::Stdio { command: command.to_string(), args, env }
    } else if let Some(url) = entry.get("url") {
        let url = url.as_str().ok_or_else(|| invalid(tr("\"url\" deve ser texto.", "\"url\" must be text.")))?;
        let headers = string_map(entry.get("headers"))
            .ok_or_else(|| invalid(tr("\"headers\" deve ser um objeto de textos.", "\"headers\" must be an object of texts.")))?;
        McpTransportDraft::Http { url: url.to_string(), headers }
    } else {
        return Err(invalid(tr(
            "falta \"command\" (programa local) ou \"url\" (servidor HTTP).",
            "missing \"command\" (local program) or \"url\" (HTTP server).",
        )));
    };
    Ok(McpServerDraft { id: None, name: name.to_string(), transport })
}

fn string_list(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(items)) => items.iter().map(|item| item.as_str().map(str::to_string)).collect(),
        _ => None,
    }
}

fn string_map(value: Option<&Value>) -> Option<Vec<SecretEntry>> {
    match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Object(map)) => {
            map.iter().map(|(name, value)| value.as_str().map(|v| SecretEntry { name: name.clone(), value: Some(v.to_string()) })).collect()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::locale::with_locale;

    fn stdio(name: &str) -> McpServerDraft {
        McpServerDraft {
            id: None,
            name: name.into(),
            transport: McpTransportDraft::Stdio {
                command: " npx ".into(),
                args: vec!["-y".into(), " ".into(), "@pacote/servidor".into()],
                env: vec![SecretEntry { name: "API_KEY".into(), value: Some("segredo".into()) }],
            },
        }
    }

    fn http(name: &str, headers: Vec<SecretEntry>) -> McpServerDraft {
        let transport = McpTransportDraft::Http { url: "https://mcp.exemplo.com/mcp/".into(), headers };
        McpServerDraft { id: None, name: name.into(), transport }
    }

    #[test]
    fn a_new_server_gets_an_id_a_prefix_and_its_secrets_apart() {
        let validated = validate_draft(stdio(" Banco de Dados "), &[], None).unwrap();
        let server = validated.server;
        assert_eq!(server.name, "Banco de Dados");
        assert_eq!(server.prefix, "bancodedados");
        assert!(server.enabled);
        assert_eq!(
            server.transport,
            McpTransport::Stdio { command: "npx".into(), args: vec!["-y".into(), "@pacote/servidor".into()], env: vec!["API_KEY".into()] }
        );
        assert_eq!(validated.secrets, vec![("API_KEY".to_string(), "segredo".to_string())]);
    }

    #[test]
    fn prefixes_never_repeat_nor_take_an_integration() {
        assert_eq!(unique_prefix("GitLab", &[]), "gitlab2");
        assert_eq!(unique_prefix("Notas", &["notas"]), "notas2");
        assert_eq!(unique_prefix("Notas", &["notas", "notas2"]), "notas3");
        assert_eq!(unique_prefix("Servidor de arquivos", &[]), "servidordear");
        assert_eq!(unique_prefix("Servidor de arquivos", &["servidordear"]), "servidordea2");
        assert_eq!(unique_prefix("☕ ✓", &[]), "mcp");
    }

    #[test]
    fn rejects_invalid_drafts() {
        with_locale(Locale::PtBr, || {
            assert!(validate_draft(stdio("  "), &[], None).unwrap_err().contains("nome"));
            let existing = validate_draft(stdio("Notas"), &[], None).unwrap().server;
            assert!(validate_draft(stdio("notas"), &[existing], None).unwrap_err().contains("Já existe"));
            let mut no_command = stdio("A");
            if let McpTransportDraft::Stdio { command, .. } = &mut no_command.transport {
                *command = " ".into();
            }
            assert!(validate_draft(no_command, &[], None).unwrap_err().contains("comando"));
            let mut bad_env = stdio("A");
            if let McpTransportDraft::Stdio { env, .. } = &mut bad_env.transport {
                env.push(SecretEntry { name: "1X".into(), value: Some("v".into()) });
            }
            assert!(validate_draft(bad_env, &[], None).unwrap_err().contains("1X"));
            let entry = |name: &str| SecretEntry { name: name.into(), value: Some("v".into()) };
            let repeated = http("H", vec![entry("Authorization"), entry("authorization")]);
            assert!(validate_draft(repeated, &[], None).unwrap_err().contains("mais de uma vez"));
            let mut bad_url = http("H", Vec::new());
            if let McpTransportDraft::Http { url, .. } = &mut bad_url.transport {
                *url = "mcp.exemplo.com".into();
            }
            assert!(validate_draft(bad_url, &[], None).unwrap_err().contains("http://"));
            // Um servidor novo precisa do valor de cada variável.
            let missing = http("H", vec![SecretEntry { name: "Authorization".into(), value: None }]);
            assert!(validate_draft(missing, &[], None).unwrap_err().contains("Authorization"));
        });
    }

    #[test]
    fn editing_keeps_id_prefix_choices_and_the_stored_values() {
        let header = SecretEntry { name: "Authorization".into(), value: Some("Bearer x".into()) };
        let mut original = validate_draft(http("Remoto", vec![header]), &[], None).unwrap().server;
        original.tool_access.insert("apagar".into(), ToolAccess::Read);
        let edit = McpServerDraft {
            id: Some(original.id.clone()),
            ..http("Remoto novo", vec![SecretEntry { name: "authorization".into(), value: None }])
        };
        let validated = validate_draft(edit, &[], Some(&original)).unwrap();
        assert_eq!(validated.server.id, original.id);
        assert_eq!(validated.server.prefix, "remoto");
        assert_eq!(validated.server.name, "Remoto novo");
        assert_eq!(validated.server.tool_access, original.tool_access);
        assert!(validated.secrets.is_empty());
        let expected = McpTransport::Http { url: "https://mcp.exemplo.com/mcp".into(), headers: vec!["authorization".into()] };
        assert_eq!(validated.server.transport, expected);
        // Trocar de transporte não aproveita os valores do outro.
        let switched = McpServerDraft {
            id: Some(original.id.clone()),
            name: "Remoto".into(),
            transport: McpTransportDraft::Stdio {
                command: "x".into(),
                args: vec![],
                env: vec![SecretEntry { name: "Authorization".into(), value: None }],
            },
        };
        assert!(validate_draft(switched, &[], Some(&original)).is_err());
    }

    #[test]
    fn tool_access_follows_the_hint_unless_the_user_chose() {
        let mut server = validate_draft(stdio("A"), &[], None).unwrap().server;
        assert_eq!(tool_access(&server, "ler", true), ToolAccess::Read);
        assert_eq!(tool_access(&server, "gravar", false), ToolAccess::Command);
        server.tool_access.insert("gravar".into(), ToolAccess::Read);
        assert_eq!(tool_access(&server, "gravar", false), ToolAccess::Read);
        assert!(is_choosable_access(ToolAccess::Read) && is_choosable_access(ToolAccess::Command));
        assert!(!is_choosable_access(ToolAccess::Write) && !is_choosable_access(ToolAccess::Edit));
    }

    #[test]
    fn reads_the_claude_and_vs_code_formats() {
        let claude = r#"{"mcpServers": {
            "arquivos": {"command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "C:\\dev"], "env": {"DEBUG": "1"}},
            "remoto": {"type": "http", "url": "https://mcp.exemplo.com/mcp", "headers": {"Authorization": "Bearer abc"}}
        }}"#;
        let drafts = parse_server_list(claude).unwrap();
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].name, "arquivos");
        assert_eq!(
            drafts[0].transport,
            McpTransportDraft::Stdio {
                command: "npx".into(),
                args: vec!["-y".into(), "@modelcontextprotocol/server-filesystem".into(), "C:\\dev".into()],
                env: vec![SecretEntry { name: "DEBUG".into(), value: Some("1".into()) }],
            }
        );
        assert_eq!(
            drafts[1].transport,
            McpTransportDraft::Http {
                url: "https://mcp.exemplo.com/mcp".into(),
                headers: vec![SecretEntry { name: "Authorization".into(), value: Some("Bearer abc".into()) }],
            }
        );
        let vs_code = r#"{"servers": {"git": {"type": "stdio", "command": "uvx", "args": ["mcp-server-git"]}}}"#;
        assert_eq!(parse_server_list(vs_code).unwrap()[0].name, "git");
        let bare = r#"{"git": {"command": "uvx"}}"#;
        assert_eq!(parse_server_list(bare).unwrap()[0].name, "git");
        with_locale(Locale::PtBr, || {
            let single = r#"{"command": "uvx", "args": ["mcp-server-git"]}"#;
            assert_eq!(parse_server_list(single).unwrap()[0].name, "Servidor");
        });
    }

    #[test]
    fn explains_what_it_cannot_read() {
        with_locale(Locale::PtBr, || {
            assert!(parse_server_list("{").unwrap_err().contains("JSON válido"));
            assert!(parse_server_list("[]").unwrap_err().contains("objeto"));
            assert!(parse_server_list(r#"{"mcpServers": {}}"#).unwrap_err().contains("Nenhum"));
            assert!(parse_server_list(r#"{"velho": {"type": "sse", "url": "https://x"}}"#).unwrap_err().contains("SSE"));
            assert!(parse_server_list(r#"{"x": {"args": []}}"#).unwrap_err().contains("\"command\""));
            assert!(parse_server_list(r#"{"x": {"command": "a", "args": [1]}}"#).unwrap_err().contains("\"args\""));
        });
    }
}
