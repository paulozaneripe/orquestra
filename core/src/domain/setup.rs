//! Configuração inicial (passo a passo): quem usa o Orquestra, integrações (o GitLab e/ou o GitHub; o YouTrack é opcional), perfil git
//! dos agentes (uma chave SSH por host de código conectado), pastas dos repositórios (opcional) e provedores de LLM.
//! Tudo aqui é público ao renderer; segredos (tokens das integrações) ficam no cofre do sistema e nunca neste estado.
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::agent::normalize_hex_color;
use crate::domain::locale::{locale, tr, Locale};


/// Etapas do passo a passo, na ordem obrigatória (a mesma da declaração). Os valores serializados são contrato: não
/// renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SetupStep {
    /// Quem usa o Orquestra: nome (obrigatório) e cor do avatar. Configurações gravadas antes de a etapa existir voltam só a ela.
    Profile,
    /// Pelo menos um host de código (GitLab ou GitHub; o YouTrack é opcional): o Git pede uma chave SSH para cada um conectado.
    Integrations,
    Git,
    /// Opcional: dá para pular e indicar as pastas depois, nas configurações.
    Repositories,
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

/// Identidade git dos agentes num host de código: nome e e-mail dos commits, a chave SSH (testada no host na configuração
/// e usada no clone, no fetch e no push) e a assinatura GPG, opcional. Cada host tem a sua, porque o GitLab da empresa e o
/// GitHub pessoal costumam ter e-mail, chave e assinatura diferentes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostGitIdentity {
    /// GitLab ou GitHub (a integração de onde vem o host).
    pub kind: IntegrationKind,
    /// Host SSH (sem esquema), tirado da URL da integração: `gitlab.empresa.com`, `github.com`.
    pub host: String,
    pub user_name: String,
    pub user_email: String,
    pub public_key_path: String,
    /// Conta que o host reconheceu pela chave no teste ao salvar (`@ana`), para o "Conectado como". Gravada a partir de 18/12.
    #[serde(default)]
    pub ssh_account: Option<String>,
    pub signing: Option<GpgSigning>,
}

impl HostGitIdentity {
    /// Chave privada correspondente (mesmo caminho sem `.pub`). O Orquestra nunca lê o conteúdo dela.
    pub fn private_key_path(&self) -> String {
        private_key_path_of(&self.public_key_path)
    }

    /// Configurações git da identidade: nome, e-mail e assinatura (desligada sem GPG, para não herdar a de outro host).
    pub fn git_config_overrides(&self) -> Vec<(String, String)> {
        let mut overrides = vec![
            ("user.name".to_string(), self.user_name.clone()),
            ("user.email".to_string(), self.user_email.clone()),
            ("commit.gpgsign".to_string(), self.signing.is_some().to_string()),
        ];
        if let Some(signing) = &self.signing {
            overrides.push(("user.signingkey".to_string(), signing.key_id.clone()));
            overrides.push(("gpg.program".to_string(), signing.program.clone()));
        }
        overrides
    }

    /// Arquivo de configuração git da identidade, incluído pelo git nos repositórios cujo remote é deste host.
    pub fn git_config_file(&self) -> String {
        let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for (key, value) in self.git_config_overrides() {
            let (section, name) = key.split_once('.').unwrap_or(("core", key.as_str()));
            match sections.iter_mut().find(|(existing, _)| existing == section) {
                Some((_, entries)) => entries.push((name.to_string(), value)),
                None => sections.push((section.to_string(), vec![(name.to_string(), value)])),
            }
        }
        sections
            .into_iter()
            .map(|(section, entries)| {
                let lines: Vec<String> = entries.iter().map(|(name, value)| format!("\t{name} = {}", quote_git_config(value))).collect();
                format!("[{section}]\n{}\n", lines.join("\n"))
            })
            .collect()
    }

    /// Remotes deste host, no formato do `includeIf "hasconfig:remote.*.url:..."`: SSH (`git@host:grupo/projeto`, com ou
    /// sem `ssh://` e porta) e HTTPS. O `**` só atravessa pastas depois de uma `/`: na forma curta vem `*/**`.
    pub fn remote_url_patterns(&self) -> Vec<String> {
        let host = &self.host;
        vec![format!("git@{host}:*/**"), format!("ssh://git@{host}/**"), format!("ssh://git@{host}:*/**"), format!("https://{host}/**")]
    }

    /// Nome do arquivo de configuração da identidade na pasta do app.
    pub fn git_config_file_name(&self) -> String {
        format!("{}.gitconfig", self.kind.tool_prefix())
    }
}

/// Valor entre aspas, como o git lê: barra invertida e aspas escapadas.
fn quote_git_config(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Identidade git própria do Orquestra: aplicada apenas nos comandos dos agentes, sem alterar o ~/.gitconfig.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitProfile {
    /// Uma identidade por host de código conectado. Perfis gravados antes (com nome, e-mail e GPG únicos) carregam sem
    /// identidades e voltam à etapa do Git.
    #[serde(default)]
    pub identities: Vec<HostGitIdentity>,
    pub verified_at: DateTime<Utc>,
}

impl GitProfile {
    pub fn identity(&self, kind: IntegrationKind) -> Option<&HostGitIdentity> {
        self.identities.iter().find(|identity| identity.kind == kind)
    }

    /// Valor de `GIT_SSH_COMMAND` para o clone, o fetch e o push dos agentes: só as chaves escolhidas (a de cada host),
    /// como no teste da configuração, e sem perguntar nada (`BatchMode`). O ssh oferece as chaves na ordem e o host aceita
    /// a que está cadastrada nele. `ssh_program` é o mesmo cliente SSH do teste.
    pub fn git_ssh_command(&self, ssh_program: &str) -> String {
        let keys: Vec<String> = self
            .identities
            .iter()
            .map(|identity| format!("-i \"{}\"", identity.private_key_path().replace('\\', "/")))
            .collect();
        format!("\"{}\" {} -o IdentitiesOnly=yes -o BatchMode=yes", ssh_program.replace('\\', "/"), keys.join(" "))
    }

    /// Configurações que valem nos comandos git dos agentes, por cima do `~/.gitconfig` do usuário: a identidade do
    /// primeiro host vale em qualquer repositório e a de cada host entra, depois, nos repositórios com remote dele (pelo
    /// arquivo da identidade em `config_dir`, incluído pelo git; sem a pasta, só a do primeiro). A ordem importa: o último
    /// valor lido vence.
    pub fn git_config_overrides(&self, config_dir: Option<&Path>) -> Vec<(String, String)> {
        let mut overrides = self.identities.first().map(HostGitIdentity::git_config_overrides).unwrap_or_default();
        // Projetos com caminhos longos passam do limite de 260 caracteres do Windows.
        overrides.push(("core.longpaths".to_string(), "true".to_string()));
        let Some(config_dir) = config_dir else { return overrides };
        for identity in &self.identities {
            let file = config_dir.join(identity.git_config_file_name()).to_string_lossy().replace('\\', "/");
            for pattern in identity.remote_url_patterns() {
                overrides.push((format!("includeIf.hasconfig:remote.*.url:{pattern}.path"), file.clone()));
            }
        }
        overrides
    }

    /// Variáveis de ambiente dos processos dos agentes: o git lê as configurações de `GIT_CONFIG_COUNT`/`_KEY_n`/
    /// `_VALUE_n` com prioridade sobre os arquivos de configuração, e o SSH de `GIT_SSH_COMMAND`. Nada pede senha no
    /// terminal (`GIT_TERMINAL_PROMPT=0`).
    pub fn agent_git_env(&self, ssh_program: &str, config_dir: Option<&Path>) -> Vec<(String, String)> {
        let overrides = self.git_config_overrides(config_dir);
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

/// Integrações do passo a passo: os hosts de código (GitLab e GitHub, pelo menos um) e o YouTrack (opcional). Os valores serializados
/// são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IntegrationKind {
    Gitlab,
    Github,
    Youtrack,
}

impl IntegrationKind {
    /// Hosts de código: o passo a passo pede pelo menos um, e cada um conectado precisa da sua chave SSH.
    pub const CODE_HOSTS: [IntegrationKind; 2] = [IntegrationKind::Gitlab, IntegrationKind::Github];

    pub fn label(self) -> &'static str {
        match self {
            IntegrationKind::Gitlab => "GitLab",
            IntegrationKind::Github => "GitHub",
            IntegrationKind::Youtrack => "YouTrack",
        }
    }

    pub fn is_code_host(self) -> bool {
        Self::CODE_HOSTS.contains(&self)
    }

    /// Prefixo das ferramentas da integração no servidor MCP do Orquestra (`youtrack_search_issues`), que é o nome visto
    /// pelos modelos.
    pub fn tool_prefix(self) -> &'static str {
        match self {
            IntegrationKind::Gitlab => "gitlab",
            IntegrationKind::Github => "github",
            IntegrationKind::Youtrack => "youtrack",
        }
    }

    /// Nome da entrada no cofre do sistema onde o token fica guardado.
    pub fn secret_name(self) -> &'static str {
        match self {
            IntegrationKind::Gitlab => "integration:gitlab",
            IntegrationKind::Github => "integration:github",
            IntegrationKind::Youtrack => "integration:youtrack",
        }
    }
}

/// API REST do GitHub: a do github.com fica em api.github.com; a do Enterprise Server, em `/api/v3` do próprio servidor.
pub fn github_api_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if is_github_com(base) {
        "https://api.github.com".to_string()
    } else {
        format!("{base}/api/v3")
    }
}

/// API GraphQL do GitHub (rascunho de PR e conversas resolvidas só existem nela).
pub fn github_graphql_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if is_github_com(base) {
        "https://api.github.com/graphql".to_string()
    } else {
        format!("{base}/api/graphql")
    }
}

fn is_github_com(base_url: &str) -> bool {
    normalize_host(base_url).is_ok_and(|host| host == "github.com" || host == "www.github.com")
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
    /// Nomes públicos apenas. Os tokens ficam no cofre, por servidor e proprietário.
    #[serde(default)]
    pub github_owners: Vec<String>,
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

    /// Perfil git com uma chave SSH para cada host de código conectado (conectar outro depois pede a chave dele).
    pub fn is_git_done(&self) -> bool {
        self.git.as_ref().is_some_and(|git| self.connected_code_hosts().iter().all(|kind| git.identity(*kind).is_some()))
    }

    /// Etapa opcional: vale concluída quando o usuário seguiu (com ou sem pastas) ou já indicou pastas.
    pub fn is_repositories_done(&self) -> bool {
        self.repositories_step_done || !self.repository_roots.is_empty()
    }

    /// Pelo menos um host de código; o YouTrack é opcional.
    pub fn is_integrations_done(&self) -> bool {
        !self.connected_code_hosts().is_empty()
    }

    /// GitLab e GitHub conectados, nessa ordem.
    pub fn connected_code_hosts(&self) -> Vec<IntegrationKind> {
        IntegrationKind::CODE_HOSTS.into_iter().filter(|kind| self.integration(*kind).is_some()).collect()
    }

    /// Integrações que podem sair: o YouTrack (opcional) e um host de código, enquanto o outro continua conectado.
    pub fn removable_integrations(&self) -> Vec<IntegrationKind> {
        let youtrack = self.integration(IntegrationKind::Youtrack).map(|connection| connection.kind);
        let code_hosts = self.connected_code_hosts();
        let removable_hosts = if code_hosts.len() > 1 { code_hosts } else { Vec::new() };
        youtrack.into_iter().chain(removable_hosts).collect()
    }

    /// Tira a integração e, de um host de código, a identidade git dele (reconectar pede a identidade de novo).
    pub fn remove_integration(&mut self, kind: IntegrationKind) {
        self.integrations.retain(|connection| connection.kind != kind);
        if let Some(git) = self.git.as_mut() {
            git.identities.retain(|identity| identity.kind != kind);
        }
    }

    /// Host SSH de um host de código conectado (o da URL da integração).
    pub fn ssh_host(&self, kind: IntegrationKind) -> Option<String> {
        self.integration(kind).and_then(|connection| normalize_host(&connection.base_url).ok())
    }

    pub fn is_providers_done(&self) -> bool {
        !self.providers.is_empty()
    }

    /// Próxima etapa pendente, respeitando a ordem obrigatória.
    pub fn current_step(&self) -> SetupStep {
        if !self.is_profile_done() {
            SetupStep::Profile
        } else if !self.is_integrations_done() {
            SetupStep::Integrations
        } else if !self.is_git_done() {
            SetupStep::Git
        } else if !self.is_repositories_done() {
            SetupStep::Repositories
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
            "Informe o endereço do servidor, por exemplo gitlab.suaempresa.com.br.",
            "Enter the server address, for example gitlab.yourcompany.com.",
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
        let mut gitlab = identity(IntegrationKind::Gitlab, "gitlab.empresa.com", "C:/Users/ana/.ssh/id_ed25519.pub");
        gitlab.signing = signing;
        GitProfile { identities: vec![gitlab], verified_at: Utc::now() }
    }

    fn identity(kind: IntegrationKind, host: &str, public_key_path: &str) -> HostGitIdentity {
        HostGitIdentity {
            kind,
            host: host.into(),
            user_name: "Ana".into(),
            user_email: "ana@empresa.com".into(),
            public_key_path: public_key_path.into(),
            ssh_account: None,
            signing: None,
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
        assert_eq!(state.current_step(), SetupStep::Integrations);

        state.upsert_integration(connection(IntegrationKind::Youtrack));
        assert_eq!(state.current_step(), SetupStep::Integrations, "pelo menos um host de código é obrigatório");
        state.upsert_integration(connection(IntegrationKind::Github));
        assert_eq!(state.current_step(), SetupStep::Git, "o GitHub sozinho basta");

        state.git = Some(profile(None));
        assert_eq!(state.current_step(), SetupStep::Git, "falta a identidade do GitHub");
        state.git.as_mut().unwrap().identities.push(identity(IntegrationKind::Github, "github.com", "C:/k/github.pub"));
        assert_eq!(state.current_step(), SetupStep::Repositories);
        state.repositories_step_done = true;
        assert_eq!(state.current_step(), SetupStep::Providers, "pular as pastas também conclui a etapa");

        state.upsert_provider(ProviderCredential { provider_id: "anthropic".into(), verified_at: Utc::now() });
        assert_eq!(state.current_step(), SetupStep::Done);

        // Conectar o GitLab depois pede a identidade dele.
        state.git.as_mut().unwrap().identities.retain(|identity| identity.kind == IntegrationKind::Github);
        state.upsert_integration(connection(IntegrationKind::Gitlab));
        assert_eq!(state.current_step(), SetupStep::Git);
        assert_eq!(state.connected_code_hosts(), [IntegrationKind::Gitlab, IntegrationKind::Github]);
        state.git = Some(profile(None));
        state.git.as_mut().unwrap().identities.push(identity(IntegrationKind::Github, "github.com", "C:/k/github.pub"));
        assert_eq!(state.current_step(), SetupStep::Done);

        // O único LLM era de um provedor que saiu do app: volta à etapa de provedores.
        assert!(state.forget_removed_providers(|id| id != "anthropic"));
        assert_eq!(state.current_step(), SetupStep::Providers);
        assert!(!state.forget_removed_providers(|_| true), "nada a esquecer");
    }

    #[test]
    fn a_git_profile_saved_with_a_single_identity_loads_without_identities() {
        let old = r#"{"userName":"Ana","userEmail":"ana@x.com","sshKeys":[],"signing":null,"verifiedAt":"2026-12-01T10:00:00Z"}"#;
        let profile: GitProfile = serde_json::from_str(old).unwrap();
        assert!(profile.identities.is_empty());
    }

    #[test]
    fn github_api_is_on_api_github_com_or_under_the_enterprise_server() {
        assert_eq!(github_api_url("https://github.com"), "https://api.github.com");
        assert_eq!(github_api_url("https://github.empresa.com/"), "https://github.empresa.com/api/v3");
        assert_eq!(github_graphql_url("https://github.com"), "https://api.github.com/graphql");
        assert_eq!(github_graphql_url("https://github.empresa.com"), "https://github.empresa.com/api/graphql");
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
    fn each_identity_signs_only_when_it_has_a_gpg_key() {
        let unsigned = identity(IntegrationKind::Gitlab, "gitlab.empresa.com", "C:/k/id.pub").git_config_overrides();
        assert!(unsigned.contains(&("commit.gpgsign".into(), "false".into())));
        assert!(!unsigned.iter().any(|(key, _)| key == "user.signingkey"));

        let mut signed = identity(IntegrationKind::Github, "github.com", "C:/k/gh.pub");
        signed.signing = Some(GpgSigning { key_id: "ABC123".into(), program: r"C:\Program Files\Git\usr\bin\gpg.exe".into() });
        assert!(signed.git_config_overrides().contains(&("user.signingkey".into(), "ABC123".into())));
        assert_eq!(
            signed.git_config_file(),
            "[user]\n\tname = \"Ana\"\n\temail = \"ana@empresa.com\"\n\tsigningkey = \"ABC123\"\n[commit]\n\tgpgsign = \"true\"\n\
             [gpg]\n\tprogram = \"C:\\\\Program Files\\\\Git\\\\usr\\\\bin\\\\gpg.exe\"\n"
        );
    }

    #[test]
    fn ssh_command_forces_the_chosen_keys() {
        let mut windows_path = profile(None);
        windows_path.identities[0].public_key_path = r"C:\Users\ana\.ssh\id_ed25519.pub".into();
        windows_path.identities.push(identity(IntegrationKind::Github, "github.com", r"C:\Users\ana\.ssh\github.pub"));
        assert_eq!(
            windows_path.git_ssh_command(r"C:\Windows\System32\OpenSSH\ssh.exe"),
            r#""C:/Windows/System32/OpenSSH/ssh.exe" -i "C:/Users/ana/.ssh/id_ed25519" -i "C:/Users/ana/.ssh/github" -o IdentitiesOnly=yes -o BatchMode=yes"#
        );
    }

    #[test]
    fn agent_env_uses_the_first_identity_and_includes_each_host_by_remote() {
        let mut profile = profile(None);
        profile.identities.push(identity(IntegrationKind::Github, "github.com", "C:/k/gh.pub"));
        let env = profile.agent_git_env("ssh", Some(Path::new(r"C:\dados\git")));
        let value = |key: &str| env.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
        assert_eq!(value("GIT_CONFIG_COUNT"), Some("12"), "3 da identidade padrão, longpaths e 4 remotes por host");
        assert_eq!((value("GIT_CONFIG_KEY_0"), value("GIT_CONFIG_VALUE_0")), (Some("user.name"), Some("Ana")));
        assert_eq!((value("GIT_CONFIG_KEY_3"), value("GIT_CONFIG_VALUE_3")), (Some("core.longpaths"), Some("true")));
        assert_eq!(value("GIT_CONFIG_KEY_8"), Some("includeIf.hasconfig:remote.*.url:git@github.com:*/**.path"));
        assert_eq!(value("GIT_CONFIG_VALUE_8"), Some("C:/dados/git/github.gitconfig"));
        assert!(value("GIT_SSH_COMMAND").unwrap().contains("IdentitiesOnly=yes"));
        assert_eq!(value("GIT_TERMINAL_PROMPT"), Some("0"));
    }

    #[test]
    fn private_key_path_drops_pub_suffix() {
        assert_eq!(profile(None).identities[0].private_key_path(), "C:/Users/ana/.ssh/id_ed25519");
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
