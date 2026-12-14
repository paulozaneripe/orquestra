//! Configuração inicial (passo a passo): quem usa o Orquestra, perfil git dos agentes, pastas dos repositórios (opcional),
//! integrações MCP e provedores de LLM.
//! Tudo aqui é público ao renderer; segredos (tokens das integrações) ficam no cofre do sistema e nunca neste estado.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::agent::normalize_hex_color;
use crate::domain::locale::{locale, tr, Locale};


/// Etapas do passo a passo, na ordem obrigatória. Os valores serializados são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SetupStep {
    /// Quem usa o Orquestra: nome (obrigatório) e cor do avatar. Configurações gravadas antes de a etapa existir voltam só a ela.
    Profile,
    Git,
    /// Opcional: dá para pular e indicar as pastas depois, nas configurações.
    Repositories,
    Integrations,
    Providers,
    Done,
}

/// Limite do nome de quem usa o Orquestra.
pub const MAX_USER_NAME_CHARS: usize = 60;

/// Quem usa o Orquestra, exibido na barra lateral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    pub name: String,
    /// Cor de fundo do avatar, `#RRGGBB` (a mesma paleta do selo dos agentes).
    pub avatar_color: String,
}

/// Letras (com acento), espaço, apóstrofo e hífen: o que aparece num nome. Números e outros símbolos, não.
pub fn is_user_name_char(c: char) -> bool {
    c.is_alphabetic() || c == ' ' || c == '\'' || c == '’' || c == '-'
}

/// Nome de quem usa o Orquestra, sem espaços sobrando; recusa vazio, longo demais, com números ou símbolos.
pub fn normalize_user_name(input: &str) -> Result<String, String> {
    let name = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(tr("Informe o seu nome.", "Enter your name.").into());
    }
    if !name.chars().all(is_user_name_char) || !name.chars().next().is_some_and(char::is_alphabetic) {
        return Err(tr(
            "O nome aceita só letras (com acento), espaço, apóstrofo e hífen.",
            "The name accepts only letters (accented too), spaces, apostrophes and hyphens.",
        )
        .into());
    }
    if name.chars().count() > MAX_USER_NAME_CHARS {
        return Err(match locale() {
            Locale::PtBr => format!("O nome passa de {MAX_USER_NAME_CHARS} caracteres."),
            Locale::En => format!("The name is longer than {MAX_USER_NAME_CHARS} characters."),
        });
    }
    Ok(name)
}

/// Cor do avatar, `#RRGGBB` como a do selo dos agentes.
pub fn normalize_avatar_color(input: &str) -> Result<String, String> {
    normalize_hex_color(input).ok_or_else(|| tr("Escolha uma cor válida para o avatar (#RRGGBB).", "Choose a valid avatar color (#RRGGBB).").into())
}

/// Assinatura GPG opcional dos commits feitos pelos agentes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpgSigning {
    pub key_id: String,
    /// Executável do gpg usado pelo git (pode ser o embutido no Git for Windows).
    pub program: String,
}

/// Identidade git própria do Orquestra: aplicada apenas nos comandos dos agentes, sem alterar o ~/.gitconfig.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitProfile {
    pub user_name: String,
    pub user_email: String,
    /// Host do GitLab (sem esquema), usado no teste SSH e como sugestão da URL da integração.
    pub gitlab_host: String,
    pub ssh_public_key_path: String,
    pub signing: Option<GpgSigning>,
    pub verified_at: DateTime<Utc>,
}

impl GitProfile {
    /// Chave privada correspondente (mesmo caminho sem `.pub`). O Orquestra nunca lê o conteúdo dela.
    pub fn ssh_private_key_path(&self) -> String {
        private_key_path_of(&self.ssh_public_key_path)
    }

    /// Valor de `GIT_SSH_COMMAND` para o fetch e o push dos agentes: força a chave escolhida, como no teste da
    /// configuração, e não pergunta nada (`BatchMode`). `ssh_program` é o mesmo cliente SSH do teste.
    pub fn git_ssh_command(&self, ssh_program: &str) -> String {
        let key = self.ssh_private_key_path().replace('\\', "/");
        format!("\"{}\" -i \"{key}\" -o IdentitiesOnly=yes -o BatchMode=yes", ssh_program.replace('\\', "/"))
    }

    /// Configurações que valem nos comandos git dos agentes: identidade e assinatura deste perfil, por cima do
    /// `~/.gitconfig` do usuário.
    pub fn git_config_overrides(&self) -> Vec<(String, String)> {
        let mut overrides = vec![
            ("user.name".to_string(), self.user_name.clone()),
            ("user.email".to_string(), self.user_email.clone()),
            ("commit.gpgsign".to_string(), self.signing.is_some().to_string()),
            // Projetos com caminhos longos passam do limite de 260 caracteres do Windows.
            ("core.longpaths".to_string(), "true".to_string()),
        ];
        if let Some(signing) = &self.signing {
            overrides.push(("user.signingkey".to_string(), signing.key_id.clone()));
            overrides.push(("gpg.program".to_string(), signing.program.clone()));
        }
        overrides
    }

    /// Variáveis de ambiente dos processos dos agentes: o git lê as configurações de `GIT_CONFIG_COUNT`/`_KEY_n`/
    /// `_VALUE_n` com prioridade sobre os arquivos de configuração, e o SSH de `GIT_SSH_COMMAND`. Nada pede senha no
    /// terminal (`GIT_TERMINAL_PROMPT=0`).
    pub fn agent_git_env(&self, ssh_program: &str) -> Vec<(String, String)> {
        let overrides = self.git_config_overrides();
        let mut env = vec![("GIT_CONFIG_COUNT".to_string(), overrides.len().to_string())];
        for (index, (key, value)) in overrides.into_iter().enumerate() {
            env.push((format!("GIT_CONFIG_KEY_{index}"), key));
            env.push((format!("GIT_CONFIG_VALUE_{index}"), value));
        }
        env.push(("GIT_SSH_COMMAND".to_string(), self.git_ssh_command(ssh_program)));
        env.push(("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()));
        env
    }
}

/// Caminho da chave privada a partir da pública (`id_ed25519.pub` -> `id_ed25519`).
pub fn private_key_path_of(public_key_path: &str) -> String {
    public_key_path.strip_suffix(".pub").unwrap_or(public_key_path).to_string()
}

/// Integrações MCP obrigatórias no passo a passo. Os valores serializados são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IntegrationKind {
    Gitlab,
    Youtrack,
}

impl IntegrationKind {
    pub const REQUIRED: [IntegrationKind; 2] = [IntegrationKind::Gitlab, IntegrationKind::Youtrack];

    pub fn label(self) -> &'static str {
        match self {
            IntegrationKind::Gitlab => "GitLab",
            IntegrationKind::Youtrack => "YouTrack",
        }
    }

    /// Prefixo das ferramentas da integração no servidor MCP do Orquestra (`youtrack_search_issues`), que é o nome visto
    /// pelos modelos.
    pub fn tool_prefix(self) -> &'static str {
        match self {
            IntegrationKind::Gitlab => "gitlab",
            IntegrationKind::Youtrack => "youtrack",
        }
    }

    /// Nome da entrada no cofre do sistema onde o token fica guardado.
    pub fn secret_name(self) -> &'static str {
        match self {
            IntegrationKind::Gitlab => "integration:gitlab",
            IntegrationKind::Youtrack => "integration:youtrack",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationConnection {
    pub kind: IntegrationKind,
    pub base_url: String,
    /// Usuário autenticado pelo token, exibido como confirmação.
    pub username: String,
    pub verified_at: DateTime<Utc>,
}

/// LLM conectado: a CLI do provedor estava instalada e logada na verificação. O nome é o das versões com chave de API e
/// fica assim porque é gravado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCredential {
    pub provider_id: String,
    pub verified_at: DateTime<Utc>,
}

/// Legado: entradas do cofre do sistema onde as versões com provedores por API guardavam as chaves. Servem só para
/// apagá-las na abertura do app.
pub const LEGACY_PROVIDER_SECRETS: [&str; 2] = ["provider:anthropic", "provider:openai"];

/// Estado persistido da configuração inicial (sem segredos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    /// Quem usa o Orquestra; ausente nas configurações gravadas antes de a etapa existir.
    #[serde(default)]
    pub user: Option<UserProfile>,
    pub git: Option<GitProfile>,
    #[serde(default)]
    pub integrations: Vec<IntegrationConnection>,
    #[serde(default)]
    pub providers: Vec<ProviderCredential>,
    /// Pastas onde o núcleo procura os repositórios locais dos projetos (Fase 5).
    #[serde(default)]
    pub repository_roots: Vec<String>,
    /// A etapa das pastas dos repositórios foi concluída ou pulada no passo a passo.
    #[serde(default)]
    pub repositories_step_done: bool,
    // Os modelos de commit e de MR da entrega (chave "deliveryTemplates", 10/12) saíram em 11/12: o padrão fica no AGENTS.md.
    // Um setup.json antigo com a chave ainda carrega (campos desconhecidos são ignorados) e ela some na próxima gravação.
}

impl SetupState {
    pub fn is_profile_done(&self) -> bool {
        self.user.is_some()
    }

    pub fn is_git_done(&self) -> bool {
        self.git.is_some()
    }

    /// Etapa opcional: vale concluída quando o usuário seguiu (com ou sem pastas) ou já indicou pastas. Configurações
    /// gravadas antes de a etapa existir já passaram dela (têm integrações) e não voltam a ela.
    pub fn is_repositories_done(&self) -> bool {
        self.repositories_step_done || !self.repository_roots.is_empty() || !self.integrations.is_empty()
    }

    pub fn is_integrations_done(&self) -> bool {
        IntegrationKind::REQUIRED.iter().all(|kind| self.integration(*kind).is_some())
    }

    pub fn is_providers_done(&self) -> bool {
        !self.providers.is_empty()
    }

    /// Próxima etapa pendente, respeitando a ordem obrigatória.
    pub fn current_step(&self) -> SetupStep {
        if !self.is_profile_done() {
            SetupStep::Profile
        } else if !self.is_git_done() {
            SetupStep::Git
        } else if !self.is_repositories_done() {
            SetupStep::Repositories
        } else if !self.is_integrations_done() {
            SetupStep::Integrations
        } else if !self.is_providers_done() {
            SetupStep::Providers
        } else {
            SetupStep::Done
        }
    }

    pub fn integration(&self, kind: IntegrationKind) -> Option<&IntegrationConnection> {
        self.integrations.iter().find(|i| i.kind == kind)
    }

    pub fn upsert_integration(&mut self, connection: IntegrationConnection) {
        self.integrations.retain(|i| i.kind != connection.kind);
        self.integrations.push(connection);
    }

    pub fn upsert_provider(&mut self, credential: ProviderCredential) {
        self.providers.retain(|p| p.provider_id != credential.provider_id);
        self.providers.push(credential);
    }

    /// Esquece as credenciais de provedores que saíram do app; devolve se alguma saiu.
    pub fn forget_removed_providers(&mut self, is_available: impl Fn(&str) -> bool) -> bool {
        let before = self.providers.len();
        self.providers.retain(|p| is_available(&p.provider_id));
        self.providers.len() != before
    }
}

/// Valida nome e e-mail usados nos commits dos agentes.
pub fn validate_identity(user_name: &str, user_email: &str) -> Result<(), String> {
    if user_name.trim().is_empty() {
        return Err(tr("Informe o nome usado nos commits.", "Enter the name used in commits.").into());
    }
    let email = user_email.trim();
    let valid_email = email
        .split_once('@')
        .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.'));
    if !valid_email || email.contains(char::is_whitespace) {
        return Err(tr("Informe um e-mail válido para os commits.", "Enter a valid email for commits.").into());
    }
    Ok(())
}

/// Extrai o host de entradas como `gitlab.empresa.com`, `https://gitlab.empresa.com/grupo` ou `git@gitlab.empresa.com`.
pub fn normalize_host(input: &str) -> Result<String, String> {
    let without_scheme = input.trim().split_once("://").map_or(input.trim(), |(_, rest)| rest);
    let without_user = without_scheme.rsplit_once('@').map_or(without_scheme, |(_, host)| host);
    let host = without_user.split(['/', ':']).next().unwrap_or_default().to_ascii_lowercase();
    let valid = !host.is_empty() && host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if valid {
        Ok(host)
    } else {
        Err(tr(
            "Informe o endereço do GitLab, por exemplo gitlab.suaempresa.com.br.",
            "Enter the GitLab address, for example gitlab.yourcompany.com.",
        )
        .into())
    }
}

/// Normaliza a URL base de uma integração: assume https quando o esquema é omitido e remove a barra final.
pub fn normalize_base_url(input: &str) -> Result<String, String> {
    let trimmed = input.trim().trim_end_matches('/');
    let url = if trimmed.contains("://") { trimmed.to_string() } else { format!("https://{trimmed}") };
    let valid = (url.starts_with("https://") || url.starts_with("http://")) && normalize_host(&url).is_ok();
    if valid {
        Ok(url)
    } else {
        Err(tr(
            "Informe a URL do servidor, por exemplo https://youtrack.suaempresa.com.br.",
            "Enter the server URL, for example https://youtrack.yourcompany.com.",
        )
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_name_keeps_letters_with_accents_and_refuses_numbers_and_symbols() {
        assert_eq!(normalize_user_name("  maria   da   Conceição ").unwrap(), "maria da Conceição");
        assert_eq!(normalize_user_name("Ana-Lúcia D’Ávila").unwrap(), "Ana-Lúcia D’Ávila");
        for invalid in ["", "  ", "Ana1", "Ana_Maria", "Ana.", "@ana", "'Ana"] {
            assert!(normalize_user_name(invalid).is_err(), "{invalid:?}");
        }
        assert!(normalize_user_name(&"a".repeat(MAX_USER_NAME_CHARS + 1)).is_err());
        assert_eq!(normalize_avatar_color(" #8250df ").unwrap(), "#8250DF");
        assert!(normalize_avatar_color("").is_err() && normalize_avatar_color("grape").is_err() && normalize_avatar_color("#12345").is_err());
    }

    fn profile(signing: Option<GpgSigning>) -> GitProfile {
        GitProfile {
            user_name: "Ana".into(),
            user_email: "ana@empresa.com".into(),
            gitlab_host: "gitlab.empresa.com".into(),
            ssh_public_key_path: "C:/Users/ana/.ssh/id_ed25519.pub".into(),
            signing,
            verified_at: Utc::now(),
        }
    }

    fn user() -> Option<UserProfile> {
        Some(UserProfile { name: "Ana".into(), avatar_color: "#2F81F7".into() })
    }

    fn connection(kind: IntegrationKind) -> IntegrationConnection {
        IntegrationConnection { kind, base_url: "https://x.com".into(), username: "ana".into(), verified_at: Utc::now() }
    }

    #[test]
    fn steps_follow_mandatory_order() {
        let mut state = SetupState::default();
        assert_eq!(state.current_step(), SetupStep::Profile);
        state.user = user();
        assert_eq!(state.current_step(), SetupStep::Git);

        state.git = Some(profile(None));
        assert_eq!(state.current_step(), SetupStep::Repositories);
        state.repositories_step_done = true;
        assert_eq!(state.current_step(), SetupStep::Integrations, "pular as pastas também conclui a etapa");

        state.upsert_integration(connection(IntegrationKind::Gitlab));
        assert_eq!(state.current_step(), SetupStep::Integrations, "YouTrack também é obrigatório");

        state.upsert_integration(connection(IntegrationKind::Youtrack));
        assert_eq!(state.current_step(), SetupStep::Providers);

        state.upsert_provider(ProviderCredential { provider_id: "anthropic".into(), verified_at: Utc::now() });
        assert_eq!(state.current_step(), SetupStep::Done);

        // O único LLM era de um provedor que saiu do app: volta à etapa de provedores.
        assert!(state.forget_removed_providers(|id| id != "anthropic"));
        assert_eq!(state.current_step(), SetupStep::Providers);
        assert!(!state.forget_removed_providers(|_| true), "nada a esquecer");
    }

    #[test]
    fn configurations_from_before_the_repositories_step_do_not_return_to_it() {
        let mut state = SetupState { user: user(), git: Some(profile(None)), ..SetupState::default() };
        state.upsert_integration(connection(IntegrationKind::Gitlab));
        assert_eq!(state.current_step(), SetupStep::Integrations);
        let with_roots =
            SetupState { user: user(), git: Some(profile(None)), repository_roots: vec!["C:/repos".into()], ..SetupState::default() };
        assert_eq!(with_roots.current_step(), SetupStep::Integrations);
    }

    #[test]
    fn upsert_replaces_instead_of_duplicating() {
        let mut state = SetupState::default();
        state.upsert_integration(connection(IntegrationKind::Gitlab));
        state.upsert_integration(connection(IntegrationKind::Gitlab));
        state.upsert_provider(ProviderCredential { provider_id: "openai".into(), verified_at: Utc::now() });
        state.upsert_provider(ProviderCredential { provider_id: "openai".into(), verified_at: Utc::now() });
        assert_eq!(state.integrations.len(), 1);
        assert_eq!(state.providers.len(), 1);
    }

    #[test]
    fn git_overrides_include_signing_only_when_configured() {
        let unsigned = profile(None).git_config_overrides();
        assert!(unsigned.contains(&("commit.gpgsign".into(), "false".into())));
        assert!(!unsigned.iter().any(|(key, _)| key == "user.signingkey"));

        let signed = profile(Some(GpgSigning { key_id: "ABC123".into(), program: "gpg".into() })).git_config_overrides();
        assert!(signed.contains(&("commit.gpgsign".into(), "true".into())));
        assert!(signed.contains(&("user.signingkey".into(), "ABC123".into())));
        assert!(signed.contains(&("gpg.program".into(), "gpg".into())));
    }

    #[test]
    fn ssh_command_forces_the_chosen_key() {
        let mut windows_path = profile(None);
        windows_path.ssh_public_key_path = r"C:\Users\ana\.ssh\id_ed25519.pub".into();
        assert_eq!(
            windows_path.git_ssh_command(r"C:\Windows\System32\OpenSSH\ssh.exe"),
            r#""C:/Windows/System32/OpenSSH/ssh.exe" -i "C:/Users/ana/.ssh/id_ed25519" -o IdentitiesOnly=yes -o BatchMode=yes"#
        );
    }

    #[test]
    fn agent_env_carries_the_overrides_and_the_ssh_command() {
        let env = profile(None).agent_git_env("ssh");
        let value = |key: &str| env.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
        assert_eq!(value("GIT_CONFIG_COUNT"), Some("4"));
        assert_eq!((value("GIT_CONFIG_KEY_0"), value("GIT_CONFIG_VALUE_0")), (Some("user.name"), Some(profile(None).user_name.as_str())));
        assert_eq!((value("GIT_CONFIG_KEY_2"), value("GIT_CONFIG_VALUE_2")), (Some("commit.gpgsign"), Some("false")));
        assert!(value("GIT_SSH_COMMAND").unwrap().contains("IdentitiesOnly=yes"));
        assert_eq!(value("GIT_TERMINAL_PROMPT"), Some("0"));
    }

    #[test]
    fn private_key_path_drops_pub_suffix() {
        assert_eq!(profile(None).ssh_private_key_path(), "C:/Users/ana/.ssh/id_ed25519");
        assert_eq!(private_key_path_of("id_rsa"), "id_rsa");
    }

    #[test]
    fn identity_requires_name_and_valid_email() {
        assert!(validate_identity("Ana", "ana@empresa.com").is_ok());
        assert!(validate_identity(" ", "ana@empresa.com").is_err());
        assert!(validate_identity("Ana", "ana@empresa").is_err());
        assert!(validate_identity("Ana", "ana empresa@x.com").is_err());
        assert!(validate_identity("Ana", "@empresa.com").is_err());
    }

    #[test]
    fn host_is_extracted_from_common_inputs() {
        for input in ["gitlab.empresa.com", "https://gitlab.empresa.com/grupo/projeto", "git@gitlab.empresa.com:grupo/p.git", " GitLab.Empresa.com "] {
            assert_eq!(normalize_host(input).unwrap(), "gitlab.empresa.com", "entrada: {input}");
        }
        assert!(normalize_host("").is_err());
        assert!(normalize_host("localhost").is_err());
    }

    #[test]
    fn base_url_defaults_to_https_and_drops_trailing_slash() {
        assert_eq!(normalize_base_url("youtrack.empresa.com/").unwrap(), "https://youtrack.empresa.com");
        assert_eq!(normalize_base_url("http://gitlab.local.dev").unwrap(), "http://gitlab.local.dev");
        assert!(normalize_base_url("ftp://x.com").is_err());
        assert!(normalize_base_url("   ").is_err());
    }
}
