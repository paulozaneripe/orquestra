//! Portas de saída: contratos que a infraestrutura implementa.
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use crate::application::events::CoreEvent;
use crate::domain::agents_md::AgentsMdSettings;
use crate::domain::locale::{locale, LanguagePreference, Locale};
use crate::domain::mcp_server::{McpServer, McpTransport};
use crate::domain::agent::{AgentProfile, ModelRef, ModelSource};
use crate::domain::attachment::{AttachmentInfo, AttachmentKind};
use crate::domain::changes::{BranchCommit, ChangedFile};
use crate::domain::effort::Effort;
use crate::domain::issue::{IssueDetails, IssueUser};
use crate::domain::conversation::{
    Conversation, ConversationCursor, ConversationPage, ConversationSearchHit, ConversationView, MessagePage, Role,
};
use crate::domain::merge_request::{JobAction, MergeRequestOverview};
use crate::domain::orchestration::Run;
use crate::domain::provider::ProviderInfo;
use crate::domain::queue::{OrchestrationQueue, QueueFlow};
use crate::domain::repository::{RunRepository, WorkCopyClose};
use crate::domain::run_overview::{RunOverview, RunStep};
use crate::domain::setup::{IntegrationKind, SetupState};
use crate::domain::tools::{ToolAccess, ToolActivity};

/// Bloco de conteúdo trocado com o LLM. O mesmo formato serve para conversa e, nas fases de ferramentas
/// (MCP, git, orquestração), para chamadas de ferramenta e seus resultados: cada adaptador traduz para a sua API.
#[derive(Debug, Clone, PartialEq)]
pub enum ContentBlock {
    Text(String),
    /// O modelo pediu para executar uma ferramenta. `input` é `Null` quando os argumentos vieram como JSON
    /// inválido ou cortado: quem executa valida contra o schema e devolve um resultado de erro.
    #[allow(dead_code)] // criado pela execução de ferramentas (Fase 3); a transcrição das CLIs já o traduz
    ToolCall { id: String, name: String, input: Value },
    /// Resultado de uma ferramenta, enviado de volta numa mensagem do usuário.
    #[allow(dead_code)] // criado pela execução de ferramentas (Fases 3 e 4); os adaptadores já o traduzem
    ToolResult { call_id: String, output: String, is_error: bool },
    /// Imagem anexada pelo usuário (PNG, JPEG, GIF ou WebP).
    Image { media_type: String, data: Binary },
    /// Documento anexado (PDF), com o nome do arquivo.
    Document { name: String, media_type: String, data: Binary },
}

/// Conteúdo binário compartilhado sem cópia; no `Debug` aparece só o tamanho (nunca o conteúdo nos logs).
#[derive(Clone, PartialEq)]
pub struct Binary(pub Arc<[u8]>);

impl Binary {
    pub fn to_base64(&self) -> String {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(&self.0)
    }
}

impl std::fmt::Debug for Binary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Binary({} bytes)", self.0.len())
    }
}

/// Mensagem enviada ao provedor (histórico já montado pela aplicação).
#[derive(Debug, Clone, PartialEq)]
pub struct PromptMessage {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

impl PromptMessage {
    pub fn text(role: Role, text: impl Into<String>) -> Self {
        Self { role, content: vec![ContentBlock::Text(text.into())] }
    }
}

/// Nome do servidor MCP do Orquestra nas CLIs: as ferramentas aparecem ao modelo como `mcp__orquestra__<ferramenta>`.
pub const TOOL_SERVER_NAME: &str = "orquestra";
/// Variável de ambiente que leva às CLIs o token da resposta (fora da linha de comando e dos arquivos).
pub const TOOL_TOKEN_ENV: &str = "ORQUESTRA_MCP_TOKEN";
/// Subcomando do executável do núcleo que roda como hook das CLIs (`orquestra-core hook <url>`).
pub const HOOK_SUBCOMMAND: &str = "hook";
/// Quanto as CLIs esperam por uma ferramenta: a chamada pode estar aguardando a aprovação do usuário no chat.
pub const TOOL_CALL_TIMEOUT_SECS: u64 = 60 * 60;

/// Servidor MCP local do Orquestra para uma resposta: a CLI se conecta a ele com o token, que identifica a conversa
/// (e o modo de permissão dela) e só vale enquanto a resposta dura.
#[derive(Clone, PartialEq)]
pub struct ToolEndpoint {
    /// Servidor MCP (GitLab e YouTrack).
    pub url: String,
    /// Onde o hook das CLIs pede a decisão sobre as ferramentas próprias delas (arquivos, terminal, git).
    pub hook_url: String,
    pub token: String,
}

impl std::fmt::Debug for ToolEndpoint {
    /// Sem o token: o pedido pode ir para logs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolEndpoint").field("url", &self.url).field("hook_url", &self.hook_url).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub system_prompt: Option<String>,
    pub messages: Vec<PromptMessage>,
    /// Ferramentas do Orquestra (GitLab, YouTrack) para esta resposta; `None` = só texto (títulos, testes de conexão).
    pub tools: Option<ToolEndpoint>,
    /// Já ajustado a um nível que o modelo aceita; `None` = sem o parâmetro (padrão do provedor).
    pub effort: Option<Effort>,
    /// Onde e com que ambiente as ferramentas próprias da CLI (terminal, arquivos, git) rodam.
    pub workspace: AgentWorkspace,
}

/// Pasta e ambiente das ferramentas próprias da CLI do agente.
#[derive(Debug, Clone, Default)]
pub struct AgentWorkspace {
    /// Pasta de trabalho (a cópia isolada do repositório); `None` = a pasta vazia da chamada.
    pub folder: Option<PathBuf>,
    /// Outras pastas que o agente pode usar: as cópias dos demais repositórios da tarefa ou, para o Planejador, as pastas
    /// raiz (para ler os repositórios antes de escolher).
    pub extra_folders: Vec<PathBuf>,
    /// Variáveis do perfil git do Orquestra (identidade, assinatura e SSH) para os comandos git do agente.
    pub env: Vec<(String, String)>,
    /// O agente testa visualmente no Chrome do usuário (extensão Claude in Chrome): só o Testador com Claude.
    pub uses_browser: bool,
}

/// Por que o modelo parou de gerar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    /// Bateu no limite de tokens de saída: a resposta está incompleta.
    MaxTokens,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    /// Todo o contexto enviado, inclusive o que veio do cache do provedor.
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl TokenUsage {
    /// Quanto da janela de contexto a conversa ocupa depois desta resposta: o que foi enviado mais o que voltou
    /// (a resposta entra no histórico da próxima chamada).
    pub fn context_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }
}

/// Resposta completa de uma chamada, já montada a partir do streaming.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatOutcome {
    pub stop_reason: StopReason,
    pub content: Vec<ContentBlock>,
    pub usage: TokenUsage,
}

impl ChatOutcome {
    pub fn cancelled(content: Vec<ContentBlock>) -> Self {
        Self { stop_reason: StopReason::Cancelled, content, usage: TokenUsage::default() }
    }
}

/// Sinal de cancelamento compartilhado entre o caso de uso e o provedor; `cancelled()` acorda quem espera.
#[derive(Debug, Clone)]
pub struct CancelSignal(Arc<watch::Sender<bool>>);

impl Default for CancelSignal {
    fn default() -> Self {
        Self(Arc::new(watch::channel(false).0))
    }
}

impl CancelSignal {
    pub fn cancel(&self) {
        self.0.send_replace(true);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }

    /// Termina quando o cancelamento for pedido (na hora, se já foi).
    pub async fn cancelled(&self) {
        let mut receiver = self.0.subscribe();
        let _ = receiver.wait_for(|cancelled| *cancelled).await;
    }
}

/// Como terminou o login da conta de um provedor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    Completed,
    /// A pessoa desistiu (ex.: fechou o navegador e clicou em Cancelar): o login foi encerrado sem mudar nada.
    Cancelled,
}

/// O que o modelo está fazendo durante a resposta: a linha de status do chat traduz cada tipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityKind {
    Thinking,
    Writing,
    Reading,
    Editing,
    Running,
    Searching,
    Browsing,
    Delegating,
    /// Outra ferramenta: o detalhe é o nome dela.
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatActivity {
    pub kind: ActivityKind,
    /// Arquivo, comando ou busca em questão: só a primeira linha, encurtada.
    pub detail: Option<String>,
}

/// Tamanho máximo do detalhe da atividade, em caracteres.
const ACTIVITY_DETAIL_MAX_CHARS: usize = 80;

impl ChatActivity {
    pub fn new(kind: ActivityKind) -> Self {
        Self { kind, detail: None }
    }

    pub fn with_detail(kind: ActivityKind, detail: &str) -> Self {
        let line = detail.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        let detail = if line.chars().count() > ACTIVITY_DETAIL_MAX_CHARS {
            format!("{}…", line.chars().take(ACTIVITY_DETAIL_MAX_CHARS - 1).collect::<String>())
        } else {
            line.to_string()
        };
        Self { kind, detail: Some(detail).filter(|d| !d.is_empty()) }
    }
}

#[cfg(test)]
mod activity_tests {
    use super::*;

    #[test]
    fn the_detail_keeps_only_the_first_line_and_is_shortened() {
        let long = "x".repeat(100);
        assert_eq!(ChatActivity::with_detail(ActivityKind::Running, &format!("\n  {long}\nsegunda")).detail.unwrap().chars().count(), 80);
        assert_eq!(ChatActivity::with_detail(ActivityKind::Reading, "  ").detail, None);
    }
}

/// Recebe os trechos de texto gerados em streaming e o andamento da resposta.
pub trait TokenSink: Send + Sync {
    fn push(&self, delta: &str);

    /// O que o modelo está fazendo agora (pensando, lendo um arquivo, rodando um comando).
    fn activity(&self, _activity: ChatActivity) {}

    /// Tokens de saída gerados até aqui (a contagem da CLI, estimada pelo texto enquanto a real não chega).
    fn output_tokens(&self, _tokens: u64) {}
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Identificador estável (persistido em conversas e agentes).
    fn id(&self) -> &str;

    fn info(&self) -> ProviderInfo;

    /// Id atual de um modelo: converte apelidos de versões anteriores, gravados em agentes, para o id do catálogo.
    fn canonical_model<'a>(&self, model: &'a str) -> &'a str {
        model
    }

    /// Tipos de anexo que o provedor lê. Texto vai como texto e funciona em todos.
    fn accepts_attachment(&self, kind: AttachmentKind) -> bool {
        kind == AttachmentKind::Text
    }

    /// Modelo para tarefas auxiliares curtas, como o título da conversa: o mais barato da conta,
    /// senão o da própria conversa. `None` = o provedor não faz essas tarefas (ex.: demonstração).
    fn utility_model(&self, _conversation_model: &str) -> Option<String> {
        None
    }

    /// Os modelos pequenos e baratos da conta, que podem ser o LLM do Orquestrador (os caros ficam de fora).
    fn utility_models(&self) -> Vec<String> {
        Vec::new()
    }

    /// Confere a conta (CLI instalada e logada) e atualiza a lista de modelos. A situação da conta fica em `info()`;
    /// o erro é só de falha inesperada ao ler os modelos.
    async fn refresh(&self) -> Result<(), String> {
        Ok(())
    }

    /// Abre o login da conta do provedor no navegador e espera a pessoa concluir ou o `cancel` (que encerra o login).
    /// Provedores internos não têm conta.
    async fn sign_in(&self, _cancel: &CancelSignal) -> Result<SignIn, String> {
        let name = self.info().name;
        Err(match locale() {
            Locale::PtBr => format!("{name} não usa conta."),
            Locale::En => format!("{name} does not use an account."),
        })
    }

    /// Gera a resposta em streaming: o texto vai para o `sink` à medida que chega.
    async fn stream_chat(
        &self,
        request: ChatRequest,
        sink: &dyn TokenSink,
        cancel: &CancelSignal,
    ) -> Result<ChatOutcome, String>;
}

/// Histórico de conversas. Os erros são de armazenamento (disco, banco) e vêm em texto para o caso de uso decidir.
pub trait ConversationRepository: Send + Sync {
    /// Grava a conversa e as suas mensagens (cria ou atualiza).
    fn save(&self, conversation: &Conversation) -> Result<(), String>;
    fn get(&self, id: &str) -> Result<Option<Conversation>, String>;
    /// Resumos do mais recente para o mais antigo, a partir do cursor (exclusivo).
    fn list(&self, limit: usize, after: Option<&ConversationCursor>) -> Result<ConversationPage, String>;
    fn delete(&self, id: &str) -> Result<bool, String>;
    /// Aplica uma alteração atômica sobre a conversa e devolve o estado resultante.
    fn update(&self, id: &str, change: &mut dyn FnMut(&mut Conversation)) -> Result<Option<Conversation>, String>;
    /// Busca no título e no conteúdo das mensagens, com acentos e maiúsculas ignorados e prefixo nos termos.
    fn search(&self, query: &str, limit: usize) -> Result<Vec<ConversationSearchHit>, String>;
    /// Respostas que estavam em andamento quando o app fechou viram canceladas. Devolve quantas.
    fn close_interrupted_replies(&self) -> Result<usize, String>;
    /// Conversas de fila cuja fila não está em `existing_queue_ids` passam para `fallback_queue_id`. Devolve quantas.
    fn move_off_missing_queues(&self, existing_queue_ids: &[String], fallback_queue_id: &str) -> Result<usize, String>;
    /// Uma execução da conversa pelo id (a mais recente vem em `Conversation::run`).
    fn find_run(&self, conversation_id: &str, run_id: &str) -> Result<Option<Run>, String>;
    /// Repositórios de todas as execuções da conversa, da mais recente à mais antiga (uma execução nova pode declarar só
    /// parte dos repositórios das anteriores).
    fn run_repositories(&self, conversation_id: &str) -> Result<Vec<RunRepository>, String>;
    /// A conversa só com as `limit` mensagens mais recentes (para abrir na interface).
    fn get_recent(&self, id: &str, limit: usize) -> Result<Option<ConversationView>, String>;
    /// Até `limit` mensagens anteriores à indicada, em ordem cronológica.
    fn messages_before(&self, conversation_id: &str, before_message_id: &str, limit: usize) -> Result<MessagePage, String>;
    /// Execução mais recente de cada conversa que já teve uma, com os totais de todas as execuções dela, da execução
    /// atualizada mais recentemente para a mais antiga. Sem as etapas (`run_steps`).
    fn latest_runs(&self) -> Result<Vec<RunOverview>, String>;
    /// Respostas dos agentes (sem o texto) nas execuções das conversas indicadas, em ordem cronológica, por conversa.
    fn run_steps(&self, conversation_ids: &[String]) -> Result<HashMap<String, Vec<RunStep>>, String>;
}

/// Conteúdo dos anexos. Um anexo nasce pendente (sem mensagem) e passa a pertencer à mensagem quando ela é gravada.
pub trait AttachmentStore: Send + Sync {
    fn add_pending(&self, info: &AttachmentInfo, data: &[u8]) -> Result<(), String>;
    /// Remove um anexo ainda não enviado. Devolve false se não existe ou já foi enviado.
    fn discard_pending(&self, id: &str) -> Result<bool, String>;
    /// Anexos pendentes na ordem pedida; erro se algum não existe ou já foi enviado.
    fn pending(&self, ids: &[String]) -> Result<Vec<AttachmentInfo>, String>;
    /// Conteúdo dos anexos indicados (pendentes ou enviados), para montar o pedido ao modelo.
    fn contents(&self, ids: &[String]) -> Result<BTreeMap<String, Binary>, String>;
    fn content(&self, id: &str) -> Result<Option<(AttachmentInfo, Binary)>, String>;
    /// Ao abrir o app: anexos que nunca foram enviados são apagados. Devolve quantos.
    fn discard_all_pending(&self) -> Result<usize, String>;
}

/// Histórico das chamadas de ferramenta: cada passo de uma chamada substitui o anterior (fica a última situação).
pub trait ToolCallLog: Send + Sync {
    fn record(&self, activity: &ToolActivity) -> Result<(), String>;
}

pub trait EventPublisher: Send + Sync {
    fn publish(&self, event: CoreEvent);
}

/// Persistência do estado da configuração inicial (sem segredos).
pub trait SetupRepository: Send + Sync {
    fn load(&self) -> SetupState;
    fn save(&self, state: &SetupState) -> Result<(), String>;
}

/// Cofre de segredos do sistema operacional (Windows Credential Manager).
pub trait SecretStore: Send + Sync {
    fn set(&self, name: &str, secret: &str) -> Result<(), String>;
    /// `Ok(None)` quando não há segredo guardado com esse nome.
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    /// Apaga o segredo; não ter nada com esse nome também é sucesso.
    fn delete(&self, name: &str) -> Result<(), String>;
}

/// Chave SSH pública encontrada em ~/.ssh (somente o arquivo .pub é lido).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyInfo {
    pub public_key_path: String,
    pub key_type: String,
    pub comment: String,
    pub fingerprint: Option<String>,
    /// A chave privada correspondente existe (o conteúdo dela nunca é lido).
    pub has_private_key: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpgKeyInfo {
    pub key_id: String,
    pub user_id: String,
}

/// O que foi encontrado na máquina para sugerir o perfil git dos agentes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitEnvironment {
    pub git_version: Option<String>,
    pub suggested_user_name: Option<String>,
    pub suggested_user_email: Option<String>,
    pub ssh_keys: Vec<SshKeyInfo>,
    /// Executável do gpg encontrado (configuração do git, PATH ou o embutido no Git for Windows).
    pub gpg_program: Option<String>,
    pub gpg_keys: Vec<GpgKeyInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshCheck {
    pub ok: bool,
    pub message: String,
    /// Conta que o host reconheceu pela chave (`@ana` no GitLab, `ana` no GitHub), quando a saudação diz.
    pub account: Option<String>,
}

/// Ferramentas de linha de comando (git, ssh, gpg) da máquina do usuário.
#[async_trait]
pub trait GitToolkit: Send + Sync {
    async fn detect(&self) -> GitEnvironment;
    /// Testa a autenticação SSH no host de código (`service` = GitLab ou GitHub, para as mensagens) com a chave indicada, do
    /// mesmo jeito que os agentes farão o push.
    async fn test_ssh(&self, host: &str, private_key_path: &str, service: &str) -> SshCheck;
}

/// Repositório achado na varredura das pastas raiz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRepository {
    pub path: String,
    pub remote_url: Option<String>,
}

/// Resultado da varredura das pastas raiz.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryScan {
    pub repositories: Vec<FoundRepository>,
    /// Pastas raiz que não existem (ou não abrem).
    pub missing_roots: Vec<String>,
}

/// Pedido de uma cópia isolada (git worktree) de um repositório local, numa branch de trabalho.
#[allow(dead_code)] // a fila abre as cópias a partir da etapa 3 da Fase 5
pub struct WorkCopyRequest<'a> {
    pub repository: &'a str,
    pub folder: &'a Path,
    /// Branch da cópia: a existente é usada; uma nova parte de `base_branch`.
    pub branch: &'a str,
    /// Branch de origem de uma branch nova; `None` = a principal do remote.
    pub base_branch: Option<&'a str>,
    /// Ambiente git do perfil do Orquestra (o fetch usa a chave SSH dele).
    pub env: &'a [(String, String)],
}

/// O que comparar com a branch base na aba Alterações.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangesTarget<'a> {
    /// A pasta da cópia isolada como está: commits da branch e o que ainda não foi commitado.
    WorkingTree,
    /// Só os commits da branch, no repositório local (a cópia já saiu).
    Branch(&'a str),
}

/// Intervalo do diff por hash completo (já conferido contra os commits da branch): `None` em `from` é onde a branch saiu
/// da base; em `to`, a versão atual (`ChangesTarget`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffRange<'a> {
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
}

/// Repositórios locais e cópias isoladas, pelo git da máquina.
#[async_trait]
pub trait RepositoryWorkspace: Send + Sync {
    /// Cliente SSH dos agentes: o mesmo do teste da configuração.
    fn ssh_program(&self) -> String;
    async fn scan(&self, roots: &[String]) -> RepositoryScan;
    /// Clona o projeto na pasta indicada (que não pode existir).
    async fn clone_repository(&self, url: &str, folder: &Path, env: &[(String, String)]) -> Result<(), String>;
    /// Cópia isolada que já existe para a branch (mantida por uma execução anterior), entre as cópias do repositório.
    async fn find_work_copy(&self, repository: &str, branch: &str) -> Option<PathBuf>;
    /// Atualiza o repositório pelo remote e cria a cópia isolada na branch pedida.
    async fn open_work_copy(&self, request: WorkCopyRequest<'_>) -> Result<(), String>;
    /// Remove a cópia, a menos que ela tenha alterações sem commit; a branch fica no repositório.
    async fn close_work_copy(&self, repository: &str, folder: &Path, env: &[(String, String)]) -> Result<WorkCopyClose, String>;
    /// Traz do remote a versão mais nova da branch base: só a referência `origin/<base>` muda (a branch da tarefa, a cópia e
    /// os arquivos ficam como estão).
    async fn fetch_base(&self, folder: &Path, base_branch: &str, env: &[(String, String)]) -> Result<(), String>;
    /// Arquivos alterados em relação ao ponto onde a branch saiu da base (`None` = a principal do remote).
    async fn changes(&self, folder: &Path, base_branch: Option<&str>, target: ChangesTarget<'_>, range: DiffRange<'_>) -> Result<Vec<ChangedFile>, String>;
    /// Se a branch existe no repositório local.
    async fn has_branch(&self, folder: &Path, branch: &str) -> bool;
    /// Commits da branch desde onde ela saiu da base, do mais novo ao mais antigo.
    async fn commits(&self, folder: &Path, base_branch: Option<&str>, target: ChangesTarget<'_>) -> Result<Vec<BranchCommit>, String>;
}

/// Valida os tokens das integrações diretamente nas APIs dos serviços.
#[async_trait]
pub trait CredentialVerifier: Send + Sync {
    /// Devolve o usuário autenticado pelo token.
    async fn verify_integration(&self, kind: IntegrationKind, base_url: &str, token: &str) -> Result<String, String>;
}

/// Agentes personalizados e ordem da fila, como ficam gravados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAgents {
    #[serde(default)]
    pub custom_agents: Vec<AgentProfile>,
    /// LLMs escolhidos para os agentes padrão (os personalizados guardam os seus no próprio perfil).
    #[serde(default)]
    pub built_in_models: BTreeMap<String, Vec<ModelRef>>,
    /// De onde vem o LLM de cada agente (padrão ou personalizado). Sem registro, vale `ModelSource::of_saved`.
    #[serde(default)]
    pub model_sources: BTreeMap<String, ModelSource>,
    /// LLM e esforço globais dos agentes, usados por quem não tem um específico.
    #[serde(default)]
    pub global_model: Option<ModelRef>,
    /// Instruções adicionais do usuário nos agentes padrão (somadas às do papel).
    #[serde(default)]
    pub built_in_instructions: BTreeMap<String, String>,
    /// Filas criadas pelo usuário (a padrão vem das sementes; dela só se grava onde para e espera o usuário).
    #[serde(default)]
    pub custom_queues: Vec<OrchestrationQueue>,
    /// Aprovação do plano e publicação da fila padrão.
    #[serde(default)]
    pub default_queue_flow: QueueFlow,
    /// Deprecado: ordem da fila única de versões anteriores. Só é lida, para migrar para uma fila personalizada.
    #[serde(default, skip_serializing)]
    pub order: Vec<String>,
}

/// Sem nada gravado, como na primeira abertura.
impl Default for StoredAgents {
    fn default() -> Self {
        Self {
            custom_agents: Vec::new(),
            built_in_models: BTreeMap::new(),
            model_sources: BTreeMap::new(),
            global_model: None,
            built_in_instructions: BTreeMap::new(),
            custom_queues: Vec::new(),
            default_queue_flow: QueueFlow::default(),
            order: Vec::new(),
        }
    }
}

/// Preferências do app como ficam gravadas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredPreferences {
    #[serde(default)]
    pub language: LanguagePreference,
}

/// Onde as preferências do app ficam gravadas.
pub trait PreferencesRepository: Send + Sync {
    fn load(&self) -> StoredPreferences;
    fn save(&self, preferences: &StoredPreferences) -> Result<(), String>;
}

/// Onde o AGENTS.md global e as escolhas por provedor ficam gravados.
pub trait AgentsMdRepository: Send + Sync {
    fn load(&self) -> AgentsMdSettings;
    fn save(&self, settings: &AgentsMdSettings) -> Result<(), String>;
}

pub trait AgentRepository: Send + Sync {
    fn load(&self) -> StoredAgents;
    fn save(&self, agents: &StoredAgents) -> Result<(), String>;
}

/// Os merge requests das branches da conversa, para a aba MRs: threads abertas, pipelines e snapshot.
#[async_trait]
pub trait MergeRequestTracker: Send + Sync {
    /// Host de código que este rastreador consulta (GitLab ou GitHub).
    fn kind(&self) -> IntegrationKind;
    /// MRs abertos ou já aceitos que saem da branch, do mais recente para o mais antigo.
    async fn merge_requests(&self, access: &IntegrationAccess, project: &str, source_branch: &str) -> Result<Vec<MergeRequestOverview>, String>;
    /// Dispara, roda de novo ou cancela um job.
    async fn run_job(&self, access: &IntegrationAccess, project: &str, job_id: u64, action: JobAction) -> Result<(), String>;
    /// Pipeline nova na branch.
    async fn start_pipeline(&self, access: &IntegrationAccess, project: &str, branch: &str) -> Result<(), String>;
    /// Marca ou desmarca o rascunho (no GitLab 14 pelo título, que vem junto; no GitHub, pelo estado do pull request).
    async fn set_draft(&self, access: &IntegrationAccess, project: &str, iid: u64, title: &str, draft: bool) -> Result<(), String>;
    /// Fecha o MR sem merge (a branch fica).
    async fn close(&self, access: &IntegrationAccess, project: &str, iid: u64) -> Result<(), String>;
}

/// A tarefa do YouTrack para a aba Tarefa, pela API REST.
#[async_trait]
pub trait IssueTracker: Send + Sync {
    /// `None` quando a tarefa não existe (ou o token não a enxerga).
    async fn issue(&self, access: &IntegrationAccess, key: &str) -> Result<Option<IssueDetails>, String>;
    /// Comenta na tarefa em nome do usuário do token (só pelo botão da aba, a pedido do usuário).
    async fn add_comment(&self, access: &IntegrationAccess, key: &str, text: &str) -> Result<(), String>;
    /// Apaga um comentário da tarefa (vai para a lixeira do YouTrack, de onde pode ser restaurado), só a pedido do usuário.
    async fn delete_comment(&self, access: &IntegrationAccess, key: &str, comment_id: &str) -> Result<(), String>;
    /// Troca o texto de um comentário da tarefa, só a pedido do usuário.
    async fn update_comment(&self, access: &IntegrationAccess, key: &str, comment_id: &str, text: &str) -> Result<(), String>;
    /// Usuários do YouTrack cujo nome ou login combina com a busca (para mencionar com @ num comentário).
    async fn search_users(&self, access: &IntegrationAccess, query: &str) -> Result<Vec<IssueUser>, String>;
}

/// Endereço e token de uma integração conectada, para as ferramentas falarem com o serviço.
#[derive(Clone)]
pub struct IntegrationAccess {
    pub base_url: String,
    pub token: String,
}

/// Ferramenta de uma integração, como o serviço a descreve (nome sem o prefixo do serviço).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    /// O que os agentes leem sobre a ferramenta, como o serviço escreveu.
    pub description: String,
    /// Resumo em português para a tela, quando a descrição do serviço vem em outra língua.
    pub summary: Option<String>,
    /// JSON Schema dos argumentos.
    pub input_schema: Value,
    pub access: ToolAccess,
}

/// Resultado de uma ferramenta no formato do MCP: blocos de conteúdo (`[{"type":"text","text":...}]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutput {
    pub content: Value,
    /// A ferramenta rodou e falhou (o agente lê o motivo e pode tentar de outro jeito).
    pub is_error: bool,
}

impl ToolOutput {
    pub fn text(text: impl Into<String>) -> Self {
        Self { content: serde_json::json!([{ "type": "text", "text": text.into() }]), is_error: false }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self { is_error: true, ..Self::text(message) }
    }
}

/// Ferramentas de uma integração (GitLab, YouTrack) oferecidas aos agentes.
#[async_trait]
pub trait ToolSource: Send + Sync {
    fn kind(&self) -> IntegrationKind;
    async fn list_tools(&self, access: &IntegrationAccess) -> Result<Vec<ToolDefinition>, String>;
    /// `Err` = não foi possível falar com o serviço; uma falha da própria ferramenta volta como `ToolOutput::error`.
    async fn call_tool(&self, access: &IntegrationAccess, name: &str, arguments: Value) -> Result<ToolOutput, String>;
}

/// Servidores MCP personalizados cadastrados (sem os valores das variáveis e cabeçalhos, que ficam no cofre).
pub trait McpServerRepository: Send + Sync {
    fn load(&self) -> Vec<McpServer>;
    fn save(&self, servers: &[McpServer]) -> Result<(), String>;
}

/// Tudo o que é preciso para falar com um servidor personalizado: o transporte e os valores do cofre. Mudou algo, a
/// conexão é refeita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpTarget {
    pub server_id: String,
    pub name: String,
    pub transport: McpTransport,
    /// Valor de cada variável (stdio) ou cabeçalho (HTTP), pelo nome.
    pub secrets: Vec<(String, String)>,
}

/// Ferramenta como o servidor personalizado a descreve.
#[derive(Debug, Clone, PartialEq)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    /// O servidor marca a ferramenta como só leitura (`annotations.readOnlyHint`).
    pub read_only_hint: bool,
}

/// Conversa MCP com os servidores personalizados: processos locais (stdio) ou HTTP streamable. As conexões ficam abertas
/// entre as chamadas.
#[async_trait]
pub trait McpConnector: Send + Sync {
    /// `Err` = não foi possível iniciar ou falar com o servidor (mensagem pronta para o usuário).
    async fn list_tools(&self, target: &McpTarget) -> Result<Vec<McpToolInfo>, String>;
    /// Uma falha da própria ferramenta volta como `ToolOutput::error`.
    async fn call_tool(&self, target: &McpTarget, name: &str, arguments: Value) -> Result<ToolOutput, String>;
    /// Encerra a conexão (e o processo, no stdio); a próxima chamada abre outra.
    async fn disconnect(&self, server_id: &str);
}
