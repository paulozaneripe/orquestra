//! Caso de uso da configuração inicial obrigatória: quem usa -> GitLab ou GitHub (o YouTrack é opcional) -> Git -> pastas
//! (opcional) -> pelo menos um LLM (pela CLI oficial, logada com a assinatura do usuário).
//! O núcleo é a fonte da verdade da ordem das etapas e só grava o que foi validado de verdade.
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chrono::Utc;
use serde::Serialize;

use crate::application::catalog_service::CatalogService;
use crate::application::error::AppError;
use crate::application::provider_connection;
use crate::application::ports::{
    CancelSignal, CredentialVerifier, GitEnvironment, GitToolkit, IntegrationAccess, LlmProvider, SecretStore, SetupRepository, SignIn, SshCheck,
};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::setup::{
    normalize_avatar_color, normalize_base_url, normalize_user_name, private_key_path_of, validate_identity, GitProfile, GpgSigning,
    HostGitIdentity, IntegrationConnection, IntegrationKind, ProviderCredential, SetupState, SetupStep, UserProfile,
    LEGACY_PROVIDER_SECRETS,
};

/// Resultado do "Testar conexão" de um provedor de LLM ou de uma integração, como o teste SSH do GitLab: deu certo ou não,
/// e a frase para a tela.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupConnectionCheck {
    pub ok: bool,
    pub message: String,
    /// Configuração depois do teste (o provedor ou a integração conta como conectado quando o teste passa).
    pub setup: SetupStatus,
}

/// Estado exposto ao renderer: o que já foi configurado e qual etapa falta.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub completed: bool,
    pub current_step: SetupStep,
    /// Integrações que o "Remover" aceita agora (um host de código enquanto o outro continua conectado).
    pub removable_integrations: Vec<IntegrationKind>,
    #[serde(flatten)]
    pub state: SetupState,
}

/// Identidade escolhida para um host de código conectado.
pub struct HostIdentityCommand {
    pub kind: IntegrationKind,
    pub user_name: String,
    pub user_email: String,
    pub public_key_path: String,
    pub signing_key_id: Option<String>,
}

pub struct SaveGitProfileCommand {
    /// Uma por host de código conectado.
    pub identities: Vec<HostIdentityCommand>,
}

pub struct SetupService {
    repository: Arc<dyn SetupRepository>,
    secrets: Arc<dyn SecretStore>,
    git: Arc<dyn GitToolkit>,
    verifier: Arc<dyn CredentialVerifier>,
    catalog: Arc<CatalogService>,
    state: Mutex<SetupState>,
    /// Logins abertos no navegador, por provedor: o número identifica cada tentativa (um clique novo substitui o anterior).
    sign_ins: Mutex<HashMap<String, (u64, CancelSignal)>>,
    next_sign_in: AtomicU64,
}

impl SetupService {
    pub fn new(
        repository: Arc<dyn SetupRepository>,
        secrets: Arc<dyn SecretStore>,
        git: Arc<dyn GitToolkit>,
        verifier: Arc<dyn CredentialVerifier>,
        catalog: Arc<CatalogService>,
    ) -> Self {
        let mut state = repository.load();
        // Provedor que não existe mais no app não conta como LLM conectado: se era o único, a configuração volta à etapa
        // de provedores.
        if state.forget_removed_providers(|id| catalog.find_provider(id).is_some()) {
            if let Err(error) = repository.save(&state) {
                eprintln!("[orquestra-core] configuração inicial não regravada: {error}");
            }
        }
        forget_legacy_provider_keys(secrets.as_ref());
        Self { repository, secrets, git, verifier, catalog, state: Mutex::new(state), sign_ins: Mutex::default(), next_sign_in: AtomicU64::new(0) }
    }

    pub fn status(&self) -> SetupStatus {
        let state = self.state.lock().unwrap().clone();
        let current_step = state.current_step();
        let removable_integrations = state.removable_integrations();
        SetupStatus { completed: current_step == SetupStep::Done, current_step, removable_integrations, state }
    }

    pub async fn detect_git(&self) -> GitEnvironment {
        self.git.detect().await
    }

    /// Testa a chave no host de código conectado (o host vem da URL da integração).
    pub async fn test_ssh(&self, kind: IntegrationKind, ssh_public_key_path: &str) -> Result<SshCheck, AppError> {
        let host = self.code_host_ssh(kind)?;
        let private_key = existing_private_key(ssh_public_key_path)?;
        Ok(self.git.test_ssh(&host, &private_key, kind.label()).await)
    }

    /// Host SSH de um host de código conectado.
    fn code_host_ssh(&self, kind: IntegrationKind) -> Result<String, AppError> {
        if !kind.is_code_host() {
            let only_code_hosts = tr("Só o GitLab e o GitHub usam chave SSH.", "Only GitLab and GitHub use an SSH key.");
            return Err(AppError::InvalidParams(only_code_hosts.into()));
        }
        self.state.lock().unwrap().ssh_host(kind).ok_or_else(|| {
            AppError::SetupStepPending(match locale() {
                Locale::PtBr => format!("Conecte o {} antes de escolher a chave SSH dele.", kind.label()),
                Locale::En => format!("Connect {} before choosing its SSH key.", kind.label()),
            })
        })
    }

    /// Etapa 1: o nome de quem usa (obrigatório) e a cor do avatar. Também troca a cor depois, pela barra lateral.
    pub fn save_user_profile(&self, name: &str, avatar_color: &str) -> Result<SetupStatus, AppError> {
        let name = normalize_user_name(name).map_err(AppError::InvalidParams)?;
        let avatar_color = normalize_avatar_color(avatar_color).map_err(AppError::InvalidParams)?;
        let user = UserProfile { name, avatar_color };
        self.update(|state| state.user = Some(user))
    }

    /// Etapa 3: uma identidade por host de código conectado. Valida o nome e o e-mail, testa a chave SSH no host
    /// (obrigatória) e confere a chave GPG (opcional) antes de gravar.
    pub async fn save_git_profile(&self, command: SaveGitProfileCommand) -> Result<SetupStatus, AppError> {
        self.require_step_done(|state| state.is_profile_done(), tr("Informe o seu nome antes do Git.", "Enter your name before Git."))?;
        self.require_step_done(
            |state| state.is_integrations_done(),
            tr("Conecte o GitLab ou o GitHub antes do Git.", "Connect GitLab or GitHub before Git."),
        )?;

        let code_hosts = self.state.lock().unwrap().connected_code_hosts();
        let mut identities = Vec::new();
        for kind in code_hosts {
            let Some(chosen) = command.identities.iter().find(|identity| identity.kind == kind) else {
                return Err(AppError::InvalidParams(match locale() {
                    Locale::PtBr => format!("Preencha a identidade do {}.", kind.label()),
                    Locale::En => format!("Fill in the {} identity.", kind.label()),
                }));
            };
            let in_host = |message: String| format!("{}: {message}", kind.label());
            validate_identity(&chosen.user_name, &chosen.user_email).map_err(|message| AppError::InvalidParams(in_host(message)))?;
            let host = self.code_host_ssh(kind)?;
            let private_key = existing_private_key(&chosen.public_key_path)?;
            let ssh = self.git.test_ssh(&host, &private_key, kind.label()).await;
            if !ssh.ok {
                return Err(AppError::VerificationFailed(ssh.message));
            }
            let signing = match chosen.signing_key_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
                None => None,
                Some(key_id) => Some(self.resolve_signing(key_id.to_string()).await?),
            };
            identities.push(HostGitIdentity {
                kind,
                host,
                user_name: chosen.user_name.trim().to_string(),
                user_email: chosen.user_email.trim().to_string(),
                public_key_path: chosen.public_key_path.clone(),
                ssh_account: ssh.account,
                signing,
            });
        }

        let profile = GitProfile { identities, verified_at: Utc::now() };
        self.update(|state| state.git = Some(profile))
    }

    /// Etapa 4, opcional: segue para os LLMs com as pastas dos repositórios indicadas ou sem nenhuma (o usuário indica
    /// depois, nas configurações).
    pub fn finish_repositories_step(&self) -> Result<SetupStatus, AppError> {
        self.require_step_done(
            |state| state.is_git_done(),
            tr("Configure o Git antes das pastas dos repositórios.", "Set up Git before the repository folders."),
        )?;
        self.update(|state| state.repositories_step_done = true)
    }

    /// Etapa 2: pelo menos um host de código (GitLab ou GitHub) e, se quiser, o YouTrack. O token só é guardado depois de aceito pelo
    /// serviço.
    pub async fn connect_integration(&self, kind: IntegrationKind, base_url: &str, token: &str) -> Result<SetupStatus, AppError> {
        self.require_step_done(
            |state| state.is_profile_done(),
            tr("Informe o seu nome antes das integrações.", "Enter your name before the integrations."),
        )?;
        let base_url = normalize_base_url(base_url).map_err(AppError::InvalidParams)?;
        if kind == IntegrationKind::Github {
            let state = self.state.lock().unwrap();
            if !state.github_owners.is_empty() && state.integration(kind).is_some_and(|c| c.base_url != base_url) {
                return Err(AppError::InvalidParams(tr("Remova os tokens por proprietário antes de mudar de servidor.", "Remove owner tokens before switching servers.").into()));
            }
        }
        let token = require_secret(token, tr("Informe o token de acesso.", "Enter the access token."))?;

        let username = self.verifier.verify_integration(kind, &base_url, token).await.map_err(AppError::VerificationFailed)?;
        self.secrets.set(kind.secret_name(), token).map_err(AppError::Internal)?;

        let connection = IntegrationConnection { kind, base_url, username, verified_at: Utc::now() };
        self.update(|state| state.upsert_integration(connection))
    }

    /// Remove o YouTrack ou um host de código enquanto o outro continua conectado (o último host não sai): a conexão, a
    /// identidade git do host e, depois de gravado, o token do cofre.
    pub fn remove_integration(&self, kind: IntegrationKind) -> Result<SetupStatus, AppError> {
        if kind == IntegrationKind::Github && !self.state.lock().unwrap().github_owners.is_empty() {
            return Err(AppError::InvalidParams(tr("Remova primeiro os tokens por proprietário.", "Remove the owner tokens first.").into()));
        }
        let is_removable = self.state.lock().unwrap().removable_integrations().contains(&kind);
        if !is_removable {
            return Err(AppError::InvalidParams(match locale() {
                Locale::PtBr => format!(
                    "O {} não pode ser removido: pelo menos um host de código (GitLab ou GitHub) continua conectado.",
                    kind.label()
                ),
                Locale::En => {
                    format!("{} can't be removed: at least one code host (GitLab or GitHub) stays connected.", kind.label())
                }
            }));
        }
        let status = self.update(|state| state.remove_integration(kind))?;
        self.secrets.delete(kind.secret_name()).map_err(AppError::Internal)?;
        Ok(status)
    }

    /// "Testar conexão" de uma integração conectada: o token guardado no cofre é conferido de novo no serviço. Passando, a
    /// conexão fica com o usuário e a hora do teste (o nome do usuário pode ter mudado no serviço). Como no teste do
    /// provedor, o resultado vem no `ok`.
    pub async fn test_integration(&self, kind: IntegrationKind) -> Result<SetupConnectionCheck, AppError> {
        let failed = |message: String| Ok(SetupConnectionCheck { ok: false, message, setup: self.status() });
        let service = kind.label();
        let Some(IntegrationAccess { base_url, token }) = self.integration_access(kind).map_err(AppError::Internal)? else {
            return failed(match locale() {
                Locale::PtBr => format!("O {service} não tem credencial salva. Use Trocar credencial para informar o token."),
                Locale::En => format!("{service} has no saved credential. Use Change credential to enter the token."),
            });
        };
        let started = Instant::now();
        match self.verifier.verify_integration(kind, &base_url, &token).await {
            Err(message) => failed(message),
            Ok(username) => {
                let elapsed = provider_connection::seconds(started.elapsed());
                let message = match locale() {
                    Locale::PtBr => format!("Conexão OK: o {service} respondeu como {username} em {elapsed}."),
                    Locale::En => format!("Connection OK: {service} replied as {username} in {elapsed}."),
                };
                let connection = IntegrationConnection { kind, base_url, username, verified_at: Utc::now() };
                let setup = self.update(|state| state.upsert_integration(connection))?;
                Ok(SetupConnectionCheck { ok: true, message, setup })
            }
        }
    }

    /// Endereço e token de uma integração conectada (para as ferramentas dos agentes). `None` = não conectada ou sem token
    /// no cofre.
    pub fn integration_access(&self, kind: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
        self.owner_access(kind, "")
    }

    pub fn owner_access(&self, kind: IntegrationKind, owner: &str) -> Result<Option<IntegrationAccess>, String> {
        let state = self.state.lock().unwrap();
        let Some(base_url) = state.integration(kind).map(|c| c.base_url.clone()) else { return Ok(None) };
        if kind == IntegrationKind::Github && state.github_owners.iter().any(|o| o.eq_ignore_ascii_case(owner)) {
            let key = github_owner_key(&base_url, owner);
            let token = self.secrets.get(&key)?.ok_or_else(|| tr("Token do proprietário ausente. Confira as integrações.", "Owner token missing. Check integrations.").to_string())?;
            return Ok(Some(IntegrationAccess { base_url, token }));
        }
        Ok(self.secrets.get(kind.secret_name())?.map(|token| IntegrationAccess { base_url, token }))
    }

    pub async fn github_owner_token(&self, owner: &str, action: &str, token: &str) -> Result<SetupStatus, AppError> {
        let owner = owner.trim();
        if owner.is_empty() || owner.len() > 100 || !owner.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
            return Err(AppError::InvalidParams(tr("Informe o nome da conta ou organização, sem @ ou barras.", "Enter an account or organization name without @ or slashes.").into()));
        }
        let kind = IntegrationKind::Github;
        let setup = self.status().state;
        let connection = setup.integration(kind).ok_or_else(|| AppError::InvalidParams(tr("Conecte o GitHub primeiro.", "Connect GitHub first.").into()))?;
        let base = &connection.base_url;
        let key = github_owner_key(base, owner);
        let exists = setup.github_owners.iter().any(|o| o.eq_ignore_ascii_case(owner));
        let saved;
        let secret = match action {
            "remove" if exists => {
                let status = self.update(|s| s.github_owners.retain(|o| !o.eq_ignore_ascii_case(owner)))?;
                self.secrets.delete(&key).map_err(AppError::Internal)?;
                return Ok(status);
            }
            "test" if exists => {
                saved = self.secrets.get(&key).map_err(AppError::Internal)?.unwrap_or_default();
                saved.as_str()
            }
            "add" if !exists => token,
            "replace" if exists => token,
            _ => return Err(AppError::InvalidParams(tr("Confira se o proprietário já está cadastrado.", "Check whether the owner is already registered.").into())),
        };
        let secret = require_secret(secret, tr("Informe o token.", "Enter a token."))?;
        self.verifier.verify_integration(kind, base, secret).await.map_err(AppError::VerificationFailed)?;
        if action == "test" { return Ok(self.status()); }
        {
            let mut state = self.state.lock().unwrap();
            if state.integration(kind) != Some(connection) || state.github_owners != setup.github_owners {
                return Err(AppError::InvalidParams(tr("A configuração mudou. Tente novamente.", "Settings changed. Try again.").into()));
            }
            self.secrets.set(&key, secret).map_err(AppError::Internal)?;
            if !exists {
                let mut next = state.clone();
                next.github_owners.push(owner.to_string());
                if let Err(error) = self.repository.save(&next) {
                    let _ = self.secrets.delete(&key);
                    return Err(AppError::Internal(error));
                }
                *state = next;
            }
        }
        Ok(self.status())
    }

    /// Etapa 5 e "Testar conexão": a CLI oficial instalada e logada e um pedido real e curto ao modelo. Passando, o
    /// provedor conta como conectado. O resultado vem no `ok`, como no teste SSH; erro só de etapa ou provedor inválido.
    pub async fn test_provider(&self, provider_id: &str) -> Result<SetupConnectionCheck, AppError> {
        let provider = self.account_provider(provider_id)?;

        // Confere a conta de novo: o usuário pode ter acabado de instalar a CLI ou de fazer login. Se só a leitura dos
        // modelos falhar, os modelos padrão continuam valendo.
        if let Err(error) = self.catalog.refresh(provider_id).await {
            eprintln!("[orquestra-core] modelos de '{provider_id}' não atualizados: {error}");
        }
        let info = provider.info();
        if !info.status.is_usable() {
            let message = info.status_detail.unwrap_or_else(|| match locale() {
                Locale::PtBr => format!("{} não está pronto.", info.name),
                Locale::En => format!("{} is not ready.", info.name),
            });
            return Ok(SetupConnectionCheck { ok: false, message, setup: self.status() });
        }
        match provider_connection::test_connection(provider.as_ref()).await {
            Err(message) => Ok(SetupConnectionCheck { ok: false, message, setup: self.status() }),
            Ok(message) => {
                let credential = ProviderCredential { provider_id: provider_id.to_string(), verified_at: Utc::now() };
                let setup = self.update(|state| state.upsert_provider(credential))?;
                Ok(SetupConnectionCheck { ok: true, message, setup })
            }
        }
    }

    /// Etapa 5 pelo app: abre o login da CLI no navegador, espera a pessoa entrar e então testa a conexão.
    /// Cancelado, nada muda (`None`).
    pub async fn sign_in_provider(&self, provider_id: &str) -> Result<Option<SetupConnectionCheck>, AppError> {
        let provider = self.account_provider(provider_id)?;
        let (attempt, cancel) = self.open_sign_in(provider_id);
        let result = provider.sign_in(&cancel).await;
        self.close_sign_in(provider_id, attempt);
        match result.map_err(AppError::VerificationFailed)? {
            SignIn::Completed => self.test_provider(provider_id).await.map(Some),
            SignIn::Cancelled => Ok(None),
        }
    }

    /// Registra um login novo do provedor. Um só por provedor: o anterior ainda aberto (ex.: navegador fechado) é
    /// encerrado e libera a CLI.
    fn open_sign_in(&self, provider_id: &str) -> (u64, CancelSignal) {
        let (attempt, cancel) = (self.next_sign_in.fetch_add(1, Ordering::SeqCst), CancelSignal::default());
        if let Some((_, previous)) = self.sign_ins.lock().unwrap().insert(provider_id.to_string(), (attempt, cancel.clone())) {
            previous.cancel();
        }
        (attempt, cancel)
    }

    /// Tira o login terminado do registro, se um mais novo não o substituiu.
    fn close_sign_in(&self, provider_id: &str, attempt: u64) {
        let mut sign_ins = self.sign_ins.lock().unwrap();
        if sign_ins.get(provider_id).is_some_and(|(current, _)| *current == attempt) {
            sign_ins.remove(provider_id);
        }
    }

    /// Encerra o login aberto no navegador para o provedor (nada a fazer se não houver).
    pub fn cancel_sign_in(&self, provider_id: &str) -> SetupStatus {
        if let Some((_, cancel)) = self.sign_ins.lock().unwrap().remove(provider_id) {
            cancel.cancel();
        }
        self.status()
    }

    /// Provedor que usa a conta do usuário, depois das etapas anteriores.
    fn account_provider(&self, provider_id: &str) -> Result<Arc<dyn LlmProvider>, AppError> {
        self.require_step_done(
            |state| state.is_integrations_done() && state.is_git_done() && state.is_repositories_done(),
            tr(
                "Conclua as integrações, o Git e as pastas dos repositórios antes dos provedores de LLM.",
                "Finish the integrations, Git and the repository folders before the LLM providers.",
            ),
        )?;
        let provider = self
            .catalog
            .find_provider(provider_id)
            .ok_or_else(|| AppError::NotFound(format!("{} '{provider_id}'", tr("provedor", "provider"))))?;
        if !provider.info().requires_account {
            return Err(AppError::InvalidParams(match locale() {
                Locale::PtBr => format!("O provedor '{provider_id}' não usa conta."),
                Locale::En => format!("Provider '{provider_id}' does not use an account."),
            }));
        }
        Ok(provider)
    }

    async fn resolve_signing(&self, key_id: String) -> Result<GpgSigning, AppError> {
        let environment = self.git.detect().await;
        let program = environment
            .gpg_program
            .ok_or_else(|| AppError::VerificationFailed(tr("O gpg não foi encontrado nesta máquina.", "gpg was not found on this machine.").into()))?;
        if !environment.gpg_keys.iter().any(|key| key.key_id == key_id) {
            return Err(AppError::VerificationFailed(match locale() {
                Locale::PtBr => format!("A chave GPG {key_id} não foi encontrada no gpg."),
                Locale::En => format!("GPG key {key_id} was not found in gpg."),
            }));
        }
        Ok(GpgSigning { key_id, program })
    }

    fn require_step_done(&self, is_done: impl Fn(&SetupState) -> bool, message: &str) -> Result<(), AppError> {
        if is_done(&self.state.lock().unwrap()) {
            Ok(())
        } else {
            Err(AppError::SetupStepPending(message.into()))
        }
    }

    /// Troca as pastas raiz dos repositórios (já normalizadas).
    pub fn save_repository_roots(&self, roots: Vec<String>) -> Result<SetupStatus, AppError> {
        self.update(|state| state.repository_roots = roots)
    }

    /// Aplica a alteração e persiste; em caso de falha na gravação, o estado em memória não muda.
    fn update(&self, change: impl FnOnce(&mut SetupState)) -> Result<SetupStatus, AppError> {
        {
            let mut state = self.state.lock().unwrap();
            let mut next = state.clone();
            change(&mut next);
            self.repository.save(&next).map_err(AppError::Internal)?;
            *state = next;
        }
        Ok(self.status())
    }
}

fn require_secret<'a>(value: &'a str, message: &str) -> Result<&'a str, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(AppError::InvalidParams(message.into()))
    } else {
        Ok(trimmed)
    }
}

/// Código legado: apaga do cofre as chaves de API das versões com provedores por API (hoje é a CLI que guarda a conta).
fn forget_legacy_provider_keys(secrets: &dyn SecretStore) {
    for name in LEGACY_PROVIDER_SECRETS {
        if let Err(error) = secrets.delete(name) {
            eprintln!("[orquestra-core] chave antiga '{name}' não apagada: {error}");
        }
    }
}

fn github_owner_key(base: &str, owner: &str) -> String {
    format!("integration:github:{base}:{}", owner.to_ascii_lowercase())
}

/// Confere que a chave pública indicada tem a privada correspondente, sem ler o conteúdo dela.
fn existing_private_key(public_key_path: &str) -> Result<String, AppError> {
    if !public_key_path.ends_with(".pub") || !Path::new(public_key_path).is_file() {
        return Err(AppError::InvalidParams(tr("Selecione uma chave SSH pública (.pub) existente.", "Select an existing public SSH key (.pub).").into()));
    }
    let private_key = private_key_path_of(public_key_path);
    if !Path::new(&private_key).is_file() {
        return Err(AppError::InvalidParams(match locale() {
            Locale::PtBr => format!("A chave privada correspondente ({private_key}) não foi encontrada."),
            Locale::En => format!("The matching private key ({private_key}) was not found."),
        }));
    }
    Ok(private_key)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use async_trait::async_trait;

    use super::*;
    use crate::adapters::outbound::providers::demo::DemoProvider;
    use crate::adapters::outbound::storage::memory::InMemorySecretStore;
    use crate::application::ports::{ChatOutcome, ChatRequest, GpgKeyInfo, StopReason, TokenSink};
    use crate::domain::provider::{ModelInfo, ProviderInfo, ProviderStatus};

    #[derive(Default)]
    struct MemoryRepository(Mutex<Option<SetupState>>);
    impl SetupRepository for MemoryRepository {
        fn load(&self) -> SetupState {
            self.0.lock().unwrap().clone().unwrap_or_default()
        }
        fn save(&self, state: &SetupState) -> Result<(), String> {
            *self.0.lock().unwrap() = Some(state.clone());
            Ok(())
        }
    }

    /// Provedor de CLI cuja conta fica pronta quando o teste "faz login"; a verificação relê a situação.
    #[derive(Default)]
    struct FakeCliProvider {
        logged_in: AtomicBool,
        verified: AtomicBool,
        /// O login fica aberto até ser cancelado (a pessoa fechou o navegador).
        abandons_sign_in: AtomicBool,
        /// Logado, mas o modelo recusa os pedidos (ex.: limite da assinatura).
        quota_exhausted: AtomicBool,
    }
    #[async_trait]
    impl LlmProvider for FakeCliProvider {
        fn id(&self) -> &str {
            "cli"
        }
        fn info(&self) -> ProviderInfo {
            let ready = self.verified.load(Ordering::SeqCst);
            ProviderInfo {
                id: "cli".into(),
                name: "CLI".into(),
                vendor: "Teste".into(),
                status: if ready { ProviderStatus::Ready } else { ProviderStatus::NeedsConfiguration },
                status_detail: (!ready).then(|| "Faça login (comando cli login).".into()),
                account: None,
                requires_account: true,
                models: vec![ModelInfo::new("m", "Modelo Teste")],
            }
        }
        async fn refresh(&self) -> Result<(), String> {
            self.verified.store(self.logged_in.load(Ordering::SeqCst), Ordering::SeqCst);
            Ok(())
        }
        async fn sign_in(&self, cancel: &CancelSignal) -> Result<SignIn, String> {
            if self.abandons_sign_in.load(Ordering::SeqCst) {
                cancel.cancelled().await;
                return Ok(SignIn::Cancelled);
            }
            self.logged_in.store(true, Ordering::SeqCst);
            Ok(SignIn::Completed)
        }
        async fn stream_chat(&self, _: ChatRequest, sink: &dyn TokenSink, _: &CancelSignal) -> Result<ChatOutcome, String> {
            if self.quota_exhausted.load(Ordering::SeqCst) {
                return Err("Limite de uso da assinatura atingido.".into());
            }
            sink.push("OK");
            Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: Vec::new(), usage: Default::default() })
        }
    }

    struct FakeGit {
        ssh_ok: bool,
        ssh_calls: AtomicUsize,
    }
    #[async_trait]
    impl GitToolkit for FakeGit {
        async fn detect(&self) -> GitEnvironment {
            GitEnvironment {
                git_version: Some("2.52".into()),
                suggested_user_name: None,
                suggested_user_email: None,
                ssh_keys: vec![],
                gpg_program: Some("gpg".into()),
                gpg_keys: vec![GpgKeyInfo { key_id: "ABC123".into(), user_id: "Ana".into() }],
            }
        }
        async fn test_ssh(&self, _: &str, _: &str, _: &str) -> SshCheck {
            self.ssh_calls.fetch_add(1, Ordering::SeqCst);
            let message = if self.ssh_ok { "ok".into() } else { "Permission denied (publickey).".into() };
            SshCheck { ok: self.ssh_ok, message, account: self.ssh_ok.then(|| "@ana".into()) }
        }
    }

    struct FakeVerifier;
    #[async_trait]
    impl CredentialVerifier for FakeVerifier {
        async fn verify_integration(&self, _: IntegrationKind, _: &str, token: &str) -> Result<String, String> {
            if token == "valido" { Ok("ana".into()) } else { Err("Token recusado (HTTP 401).".into()) }
        }
    }

    struct Harness {
        service: SetupService,
        repository: Arc<MemoryRepository>,
        secrets: Arc<InMemorySecretStore>,
        provider: Arc<FakeCliProvider>,
        _keys: tempdir::KeyFiles,
    }

    fn harness(ssh_ok: bool) -> Harness {
        harness_with_secrets(ssh_ok, Arc::new(InMemorySecretStore::default()))
    }

    fn harness_with_secrets(ssh_ok: bool, secrets: Arc<InMemorySecretStore>) -> Harness {
        let provider = Arc::new(FakeCliProvider::default());
        let catalog = Arc::new(CatalogService::new(vec![Arc::new(DemoProvider), provider.clone()]));
        let repository = Arc::new(MemoryRepository::default());
        let git = Arc::new(FakeGit { ssh_ok, ssh_calls: AtomicUsize::new(0) });
        let service = SetupService::new(repository.clone(), secrets.clone(), git, Arc::new(FakeVerifier), catalog);
        // A etapa do nome tem os próprios testes; nos outros, ela já foi feita.
        service.save_user_profile("Ana", "#2F81F7").unwrap();
        Harness { service, repository, secrets, provider, _keys: tempdir::KeyFiles::create() }
    }

    fn fresh_harness() -> Harness {
        let h = harness(true);
        h.repository.save(&SetupState::default()).unwrap();
        let service = SetupService::new(
            h.repository.clone(),
            h.secrets.clone(),
            Arc::new(FakeGit { ssh_ok: true, ssh_calls: AtomicUsize::new(0) }),
            Arc::new(FakeVerifier),
            Arc::new(CatalogService::new(vec![Arc::new(DemoProvider), h.provider.clone()])),
        );
        Harness { service, ..h }
    }

    #[tokio::test]
    async fn the_name_comes_first_and_is_required() {
        let h = fresh_harness();
        assert_eq!(h.service.status().current_step, SetupStep::Profile);
        let git = h.service.save_git_profile(git_command(&h, None)).await;
        assert!(matches!(git, Err(AppError::SetupStepPending(_))), "o Git vem depois do nome");

        for invalid in ["", "   ", "Ana 2", "Ana@", "-Ana"] {
            assert!(matches!(h.service.save_user_profile(invalid, "#2F81F7"), Err(AppError::InvalidParams(_))), "{invalid:?}");
        }
        assert!(matches!(h.service.save_user_profile("Ana", "azul"), Err(AppError::InvalidParams(_))));
        assert!(h.repository.load().user.is_none(), "nada gravado com dado inválido");

        let status = h.service.save_user_profile("  João   D'Ávila-Souza ", "#8250df").unwrap();
        let user = status.state.user.unwrap();
        assert_eq!(user.name, "João D'Ávila-Souza");
        assert_eq!(user.avatar_color, "#8250DF");
        assert_eq!(status.current_step, SetupStep::Integrations);
    }

    #[tokio::test]
    async fn a_setup_saved_before_the_name_step_only_asks_for_the_name() {
        let h = harness(true);
        complete_git_and_integrations(&h).await;
        h.provider.logged_in.store(true, Ordering::SeqCst);
        h.service.test_provider("cli").await.unwrap();
        let mut old = h.repository.load();
        old.user = None;
        h.repository.save(&old).unwrap();
        let reopened = SetupService::new(
            h.repository.clone(),
            h.secrets.clone(),
            Arc::new(FakeGit { ssh_ok: true, ssh_calls: AtomicUsize::new(0) }),
            Arc::new(FakeVerifier),
            Arc::new(CatalogService::new(vec![Arc::new(DemoProvider), h.provider.clone()])),
        );
        assert_eq!(reopened.status().current_step, SetupStep::Profile);
        assert_eq!(reopened.save_user_profile("Ana", "#2F81F7").unwrap().current_step, SetupStep::Done);
    }

    fn identity_command(h: &Harness, kind: IntegrationKind, signing_key_id: Option<&str>) -> HostIdentityCommand {
        HostIdentityCommand {
            kind,
            user_name: " Ana ".into(),
            user_email: "ana@empresa.com".into(),
            public_key_path: h._keys.public_key.clone(),
            signing_key_id: signing_key_id.map(String::from),
        }
    }

    fn git_command(h: &Harness, signing_key_id: Option<&str>) -> SaveGitProfileCommand {
        SaveGitProfileCommand { identities: vec![identity_command(h, IntegrationKind::Gitlab, signing_key_id)] }
    }

    async fn connect_gitlab_and_youtrack(h: &Harness) {
        h.service.connect_integration(IntegrationKind::Gitlab, "https://gitlab.empresa.com/", "valido").await.unwrap();
        h.service.connect_integration(IntegrationKind::Youtrack, "youtrack.empresa.com", "valido").await.unwrap();
    }

    async fn complete_git_and_integrations(h: &Harness) {
        connect_gitlab_and_youtrack(h).await;
        h.service.save_git_profile(git_command(h, None)).await.unwrap();
        h.service.finish_repositories_step().unwrap();
    }

    #[tokio::test]
    async fn git_profile_is_saved_only_after_ssh_succeeds() {
        let failing = harness(false);
        connect_gitlab_and_youtrack(&failing).await;
        let error = failing.service.save_git_profile(git_command(&failing, None)).await.unwrap_err();
        assert!(matches!(error, AppError::VerificationFailed(_)));
        assert!(failing.repository.load().git.is_none());

        let ok = harness(true);
        connect_gitlab_and_youtrack(&ok).await;
        let status = ok.service.save_git_profile(git_command(&ok, None)).await.unwrap();
        let git = status.state.git.unwrap();
        assert_eq!(git.identities[0].user_name, "Ana");
        assert_eq!((git.identities[0].kind, git.identities[0].host.as_str()), (IntegrationKind::Gitlab, "gitlab.empresa.com"));
        assert_eq!(status.current_step, SetupStep::Repositories);
        assert!(ok.repository.load().git.is_some(), "persistido");
    }

    #[tokio::test]
    async fn signing_key_must_exist_in_gpg() {
        let h = harness(true);
        connect_gitlab_and_youtrack(&h).await;
        let error = h.service.save_git_profile(git_command(&h, Some("NAOEXISTE"))).await.unwrap_err();
        assert!(matches!(error, AppError::VerificationFailed(_)));

        let status = h.service.save_git_profile(git_command(&h, Some("ABC123"))).await.unwrap();
        assert_eq!(status.state.git.unwrap().identities[0].signing.as_ref().unwrap().key_id, "ABC123");
    }

    #[tokio::test]
    async fn steps_cannot_be_skipped() {
        let h = harness(true);
        let git = h.service.save_git_profile(git_command(&h, None)).await;
        assert!(matches!(git, Err(AppError::SetupStepPending(_))), "as integrações vêm antes do Git");

        h.service.connect_integration(IntegrationKind::Gitlab, "gitlab.empresa.com", "valido").await.unwrap();
        assert!(matches!(h.service.finish_repositories_step(), Err(AppError::SetupStepPending(_))), "o Git vem antes das pastas");

        assert_eq!(h.service.save_git_profile(git_command(&h, None)).await.unwrap().current_step, SetupStep::Repositories);
        h.provider.logged_in.store(true, Ordering::SeqCst);
        let provider = h.service.test_provider("cli").await;
        assert!(matches!(provider, Err(AppError::SetupStepPending(_))), "a etapa das pastas vem antes, mesmo pulada");
        assert_eq!(h.service.finish_repositories_step().unwrap().current_step, SetupStep::Providers);
    }

    #[tokio::test]
    async fn the_github_alone_is_enough_and_each_connected_host_needs_its_identity() {
        let h = harness(true);
        h.service.connect_integration(IntegrationKind::Youtrack, "youtrack.empresa.com", "valido").await.unwrap();
        let status = h.service.connect_integration(IntegrationKind::Github, "github.com", "valido").await.unwrap();
        assert_eq!(status.current_step, SetupStep::Git, "sem o GitLab");

        let only_gitlab = h.service.save_git_profile(git_command(&h, None)).await;
        assert!(matches!(only_gitlab, Err(AppError::InvalidParams(_))), "falta a identidade do GitHub");
        let mut github = identity_command(&h, IntegrationKind::Github, Some("ABC123"));
        github.user_email = "ana@pessoal".into();
        let invalid_email = h.service.save_git_profile(SaveGitProfileCommand { identities: vec![github] }).await;
        assert!(matches!(invalid_email, Err(AppError::InvalidParams(message)) if message.starts_with("GitHub:")));

        let github = identity_command(&h, IntegrationKind::Github, Some("ABC123"));
        let git = h.service.save_git_profile(SaveGitProfileCommand { identities: vec![github] }).await.unwrap().state.git.unwrap();
        assert_eq!((git.identities.len(), git.identities[0].host.as_str()), (1, "github.com"));
        assert_eq!(git.identities[0].signing.as_ref().map(|signing| signing.key_id.as_str()), Some("ABC123"), "GPG do próprio host");

        let not_connected = h.service.test_ssh(IntegrationKind::Gitlab, &h._keys.public_key).await;
        assert!(matches!(not_connected, Err(AppError::SetupStepPending(_))), "o GitLab não está conectado");
        assert!(h.service.test_ssh(IntegrationKind::Github, &h._keys.public_key).await.unwrap().ok);
    }

    #[tokio::test]
    async fn youtrack_is_optional_and_a_code_host_is_removed_only_while_the_other_stays_connected() {
        let h = harness(true);
        h.service.connect_integration(IntegrationKind::Youtrack, "youtrack.empresa.com", "valido").await.unwrap();
        h.service.connect_integration(IntegrationKind::Gitlab, "gitlab.empresa.com", "valido").await.unwrap();
        let status = h.service.connect_integration(IntegrationKind::Github, "github.com", "valido").await.unwrap();
        assert_eq!(status.removable_integrations, vec![IntegrationKind::Youtrack, IntegrationKind::Gitlab, IntegrationKind::Github]);
        let identities = vec![identity_command(&h, IntegrationKind::Gitlab, None), identity_command(&h, IntegrationKind::Github, None)];
        h.service.save_git_profile(SaveGitProfileCommand { identities }).await.unwrap();

        let status = h.service.remove_integration(IntegrationKind::Github).unwrap();
        let kinds: Vec<_> = status.state.integrations.iter().map(|connection| connection.kind).collect();
        assert_eq!(kinds, vec![IntegrationKind::Youtrack, IntegrationKind::Gitlab]);
        let identities: Vec<_> = status.state.git.as_ref().unwrap().identities.iter().map(|identity| identity.kind).collect();
        assert_eq!(identities, vec![IntegrationKind::Gitlab], "a identidade do GitHub sai junto");
        assert_eq!(status.current_step, SetupStep::Repositories, "o GitLab segue com a identidade dele");
        assert_eq!(h.secrets.get("integration:github").unwrap(), None);

        assert_eq!(status.removable_integrations, vec![IntegrationKind::Youtrack], "o GitLab é o último host");
        assert!(matches!(h.service.remove_integration(IntegrationKind::Gitlab), Err(AppError::InvalidParams(_))));
        assert!(h.secrets.get("integration:gitlab").unwrap().is_some());

        let status = h.service.remove_integration(IntegrationKind::Youtrack).unwrap();
        assert_eq!(status.state.integrations.iter().map(|connection| connection.kind).collect::<Vec<_>>(), vec![IntegrationKind::Gitlab]);
        assert_eq!(status.current_step, SetupStep::Repositories, "sem o YouTrack a configuração segue completa");
        assert!(status.removable_integrations.is_empty());
        assert_eq!(h.secrets.get("integration:youtrack").unwrap(), None);
    }

    #[tokio::test]
    async fn github_token_by_owner() {
        let h = harness(true);
        let kind = IntegrationKind::Github;
        let base = "https://github.com";
        h.service.connect_integration(kind, base, "valido").await.unwrap();
        h.secrets.set(kind.secret_name(), "personal").unwrap();
        let status = h.service.github_owner_token("Acme-Labs", "add", "valido").await.unwrap();
        assert!(!serde_json::to_string(&status).unwrap().contains("valido"));
        let access = |project: &str| h.service.owner_access(kind, crate::application::tool_hub::project_owner(project));
        assert_eq!(access("/acme-labs/app/").unwrap().unwrap().token, "valido");
        assert_eq!(access("ana/app").unwrap().unwrap().token, "personal");
        assert!(h.service.github_owner_token("acme-Labs", "add", "valido").await.is_err());
        assert!(h.service.github_owner_token("acme-labs", "replace", "bad").await.is_err());
        h.service.github_owner_token("Acme-Labs", "test", "").await.unwrap();
        h.secrets.delete(&github_owner_key(base, "Acme-Labs")).unwrap();
        assert!(access("Acme-Labs/app").is_err());
        h.service.github_owner_token("Acme-Labs", "remove", "").await.unwrap();
        assert_eq!(access("Acme-Labs/app").unwrap().unwrap().token, "personal");
    }

    #[tokio::test]
    async fn tests_the_saved_integration_token_again() {
        let h = harness(true);
        let check = h.service.test_integration(IntegrationKind::Gitlab).await.unwrap();
        assert!(!check.ok && check.message.contains("não tem credencial salva"), "{check:?}");

        h.service.connect_integration(IntegrationKind::Gitlab, "gitlab.empresa.com", "valido").await.unwrap();
        let check = h.service.test_integration(IntegrationKind::Gitlab).await.unwrap();
        assert!(check.ok && check.message.starts_with("Conexão OK: o GitLab respondeu como ana em "), "{check:?}");

        // O token foi revogado no serviço: o teste falha com a mensagem do serviço e a conexão gravada continua.
        h.secrets.set("integration:gitlab", "invalido").unwrap();
        let check = h.service.test_integration(IntegrationKind::Gitlab).await.unwrap();
        assert!(!check.ok && check.message == "Token recusado (HTTP 401).", "{check:?}");
        assert_eq!(check.setup.state.integrations.len(), 1);
    }

    #[tokio::test]
    async fn rejected_tokens_are_never_stored() {
        let h = harness(true);
        let error = h.service.connect_integration(IntegrationKind::Gitlab, "gitlab.empresa.com", "invalido").await.unwrap_err();
        assert!(matches!(error, AppError::VerificationFailed(_)));
        assert_eq!(h.secrets.get("integration:gitlab").unwrap(), None);
        assert!(h.service.status().state.integrations.is_empty());
    }

    #[tokio::test]
    async fn completes_once_a_provider_cli_is_logged_in() {
        let h = harness(true);
        complete_git_and_integrations(&h).await;

        let check = h.service.test_provider("cli").await.unwrap();
        assert!(!check.ok && check.message == "Faça login (comando cli login).", "{check:?}");
        assert!(!h.service.status().completed);

        // O usuário fez login na CLI e clicou em Testar conexão: a conta é conferida de novo e o modelo responde.
        h.provider.logged_in.store(true, Ordering::SeqCst);
        let check = h.service.test_provider("cli").await.unwrap();
        assert!(check.ok && check.message.starts_with("Conexão OK: Modelo Teste respondeu em "), "{check:?}");
        let status = check.setup;
        assert!(status.completed);
        assert_eq!(status.current_step, SetupStep::Done);
        assert_eq!(status.state.providers[0].provider_id, "cli");
        assert_eq!(h.secrets.get("integration:gitlab").unwrap().as_deref(), Some("valido"));
    }

    #[tokio::test]
    async fn a_logged_in_provider_whose_model_refuses_is_not_connected() {
        let h = harness(true);
        complete_git_and_integrations(&h).await;
        h.provider.logged_in.store(true, Ordering::SeqCst);
        h.provider.quota_exhausted.store(true, Ordering::SeqCst);
        let check = h.service.test_provider("cli").await.unwrap();
        assert!(!check.ok && check.message == "Limite de uso da assinatura atingido.");
        assert!(check.setup.state.providers.is_empty());
    }

    #[tokio::test]
    async fn signing_in_from_the_app_connects_the_provider() {
        let h = harness(true);
        complete_git_and_integrations(&h).await;
        let check = h.service.sign_in_provider("cli").await.unwrap().expect("login concluído");
        assert!(check.ok && check.setup.completed);
        assert_eq!(check.setup.state.providers[0].provider_id, "cli");
    }

    #[tokio::test]
    async fn an_abandoned_sign_in_is_cancelled_without_connecting() {
        let h = Arc::new(harness(true));
        complete_git_and_integrations(&h).await;
        h.provider.abandons_sign_in.store(true, Ordering::SeqCst);
        let pending = tokio::spawn({
            let h = h.clone();
            async move { h.service.sign_in_provider("cli").await }
        });
        while h.service.sign_ins.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        h.service.cancel_sign_in("cli");
        assert!(pending.await.unwrap().unwrap().is_none(), "cancelado não testa nem conecta");
        assert!(h.service.status().state.providers.is_empty());
        assert!(h.service.sign_ins.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_new_sign_in_closes_the_one_left_open() {
        let h = Arc::new(harness(true));
        complete_git_and_integrations(&h).await;
        h.provider.abandons_sign_in.store(true, Ordering::SeqCst);
        let first = tokio::spawn({
            let h = h.clone();
            async move { h.service.sign_in_provider("cli").await }
        });
        while h.service.sign_ins.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        h.provider.abandons_sign_in.store(false, Ordering::SeqCst);
        let second = h.service.sign_in_provider("cli").await.unwrap().expect("login concluído");
        assert!(second.ok && second.setup.completed);
        assert!(first.await.unwrap().is_ok(), "o login abandonado termina cancelado, sem erro");
    }

    #[tokio::test]
    async fn demo_and_unknown_providers_are_rejected() {
        let h = harness(true);
        complete_git_and_integrations(&h).await;
        assert!(matches!(h.service.test_provider("demo").await, Err(AppError::InvalidParams(_))));
        assert!(matches!(h.service.sign_in_provider("demo").await, Err(AppError::InvalidParams(_))));
        assert!(matches!(h.service.test_provider("xyz").await, Err(AppError::NotFound(_))));
    }

    #[test]
    fn api_keys_of_previous_versions_are_erased_on_start() {
        let secrets = Arc::new(InMemorySecretStore::default());
        secrets.set("provider:anthropic", "sk-ant-antiga").unwrap();
        secrets.set("provider:openai", "sk-antiga").unwrap();
        secrets.set("integration:youtrack", "token").unwrap();
        let _h = harness_with_secrets(true, secrets.clone());
        assert_eq!(secrets.get("provider:anthropic").unwrap(), None);
        assert_eq!(secrets.get("provider:openai").unwrap(), None);
        assert_eq!(secrets.get("integration:youtrack").unwrap().as_deref(), Some("token"), "tokens das integrações ficam");
    }

    /// Arquivos de chave temporários: o serviço confere que .pub e privada existem (sem ler o conteúdo).
    mod tempdir {
        use std::fs;
        use std::path::PathBuf;

        pub struct KeyFiles {
            dir: PathBuf,
            pub public_key: String,
        }

        impl KeyFiles {
            pub fn create() -> Self {
                let dir = std::env::temp_dir().join(format!("orquestra-test-{}", uuid::Uuid::new_v4()));
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join("id_test"), "privada").unwrap();
                fs::write(dir.join("id_test.pub"), "ssh-ed25519 AAAA teste").unwrap();
                let public_key = dir.join("id_test.pub").to_string_lossy().into_owned();
                Self { dir, public_key }
            }
        }

        impl Drop for KeyFiles {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.dir);
            }
        }
    }
}
