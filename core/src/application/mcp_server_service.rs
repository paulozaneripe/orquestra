//! Servidores MCP personalizados: o cadastro (com os valores das variáveis e cabeçalhos no cofre do sistema), a situação
//! da conexão de cada um e as ferramentas que vão a todos os agentes pela central de ferramentas.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::task::JoinSet;

use crate::application::error::AppError;
use crate::application::ports::{McpConnector, McpServerRepository, McpTarget, McpToolInfo, SecretStore, ToolDefinition, ToolOutput};
use crate::domain::locale::{locale, Locale};
use crate::domain::mcp_server::{
    default_tool_access, is_choosable_access, parse_server_list, tool_access, validate_draft, McpServer, McpServerDraft, McpTransport,
};
use crate::domain::tools::ToolAccess;

/// Um servidor que falhou só é tentado de novo depois disto (a não ser que o usuário peça), para não atrasar cada resposta.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// Quanto uma resposta espera pela lista de um servidor que ainda não conectou; passando disso, segue sem ele.
const REPLY_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
enum ConnectionState {
    Connected(Vec<McpToolInfo>),
    Failed { error: String, at: Instant },
}

/// Situação do servidor na tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum McpServerStatus {
    Connected,
    Failed,
    Disabled,
    /// Ligado e ainda sem a primeira conexão.
    Pending,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolView {
    pub name: String,
    pub description: String,
    pub access: ToolAccess,
    /// O que o servidor marca (leitura) ou, sem marca, ação: a escolha do usuário volta a isto.
    pub default_access: ToolAccess,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerView {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub enabled: bool,
    /// Sem os valores das variáveis e cabeçalhos: só os nomes.
    pub transport: McpTransport,
    pub status: McpServerStatus,
    pub error: Option<String>,
    pub tools: Vec<McpToolView>,
}

pub struct McpServerService {
    repository: Arc<dyn McpServerRepository>,
    secrets: Arc<dyn SecretStore>,
    connector: Arc<dyn McpConnector>,
    servers: Mutex<Vec<McpServer>>,
    states: Mutex<HashMap<String, ConnectionState>>,
}

impl McpServerService {
    pub fn new(repository: Arc<dyn McpServerRepository>, secrets: Arc<dyn SecretStore>, connector: Arc<dyn McpConnector>) -> Self {
        let servers = repository.load();
        Self { repository, secrets, connector, servers: Mutex::new(servers), states: Mutex::default() }
    }

    /// Servidores para a tela, conectando os ligados que ainda não conectaram (em paralelo).
    pub async fn list(self: &Arc<Self>) -> Vec<McpServerView> {
        let pending: Vec<McpServer> = self.servers().into_iter().filter(|s| s.enabled && !self.has_state(&s.id)).collect();
        self.connect_all(pending).await;
        self.servers().iter().map(|server| self.view(server)).collect()
    }

    /// Na abertura do app: conecta os servidores ligados sem atrasar nada (a primeira vez pode baixar o pacote).
    pub async fn warm_up(self: &Arc<Self>) {
        let enabled: Vec<McpServer> = self.servers().into_iter().filter(|s| s.enabled).collect();
        self.connect_all(enabled).await;
    }

    pub async fn save(self: &Arc<Self>, draft: McpServerDraft) -> Result<McpServerView, AppError> {
        self.save_with(draft, None).await
    }

    /// Confere um cadastro novo sem gravar: o mesmo que `save` exige. Devolve o servidor como ficaria.
    pub fn validate_new(&self, draft: McpServerDraft) -> Result<McpServer, AppError> {
        validate_draft(draft, &self.servers(), None).map(|validated| validated.server).map_err(AppError::RuleViolated)
    }

    /// Cadastra um servidor novo ligado ou desligado. Desligado, ele não conecta: o usuário completa o cadastro (os valores
    /// das variáveis e cabeçalhos) e liga depois.
    pub async fn add(self: &Arc<Self>, draft: McpServerDraft, enabled: bool) -> Result<McpServerView, AppError> {
        self.save_with(McpServerDraft { id: None, ..draft }, Some(enabled)).await
    }

    /// `enabled` vale só para um servidor novo; o editado mantém o que tinha.
    async fn save_with(self: &Arc<Self>, draft: McpServerDraft, enabled: Option<bool>) -> Result<McpServerView, AppError> {
        let servers = self.servers();
        let previous = match &draft.id {
            Some(id) => Some(servers.iter().find(|s| &s.id == id).cloned().ok_or_else(|| AppError::NotFound(id.clone()))?),
            None => None,
        };
        let others: Vec<McpServer> = servers.iter().filter(|s| Some(&s.id) != draft.id.as_ref()).cloned().collect();
        let validated = validate_draft(draft, &others, previous.as_ref()).map_err(AppError::RuleViolated)?;
        let mut server = validated.server;
        if let (None, Some(enabled)) = (&previous, enabled) {
            server.enabled = enabled;
        }

        // Valor vazio = ainda sem valor (cadastro feito pelo chat livre, que não recebe segredos): o usuário informa na tela.
        for (name, value) in validated.secrets.iter().filter(|(_, value)| !value.is_empty()) {
            self.secrets.set(&secret_key(&server.id, &server.transport, name), value).map_err(AppError::Internal)?;
        }
        // Valores que saíram do cadastro (ou do transporte anterior) deixam o cofre.
        if let Some(previous) = &previous {
            let same_kind = previous.transport.secret_kind() == server.transport.secret_kind();
            for name in previous.transport.secret_names() {
                let kept = same_kind && server.transport.secret_names().iter().any(|n| n.eq_ignore_ascii_case(name));
                if !kept {
                    self.secrets.delete(&secret_key(&previous.id, &previous.transport, name)).map_err(AppError::Internal)?;
                }
            }
        }

        let mut updated = others;
        match servers.iter().position(|s| s.id == server.id) {
            // Editado: fica no mesmo lugar da lista.
            Some(index) => updated.insert(index, server.clone()),
            None => updated.push(server.clone()),
        }
        self.persist(updated)?;
        self.reset_connection(&server.id).await;
        if server.enabled {
            self.connect(&server).await;
        }
        Ok(self.view(&server))
    }

    pub async fn remove(&self, id: &str) -> Result<(), AppError> {
        let servers = self.servers();
        let server = servers.iter().find(|s| s.id == id).cloned().ok_or_else(|| AppError::NotFound(id.to_string()))?;
        for name in server.transport.secret_names() {
            self.secrets.delete(&secret_key(&server.id, &server.transport, name)).map_err(AppError::Internal)?;
        }
        self.persist(servers.into_iter().filter(|s| s.id != id).collect())?;
        self.reset_connection(id).await;
        Ok(())
    }

    pub async fn set_enabled(self: &Arc<Self>, id: &str, enabled: bool) -> Result<McpServerView, AppError> {
        let server = self.update(id, |server| server.enabled = enabled)?;
        self.reset_connection(id).await;
        if enabled {
            self.connect(&server).await;
        }
        Ok(self.view(&server))
    }

    /// Leitura ou ação para uma ferramenta; escolher o que o servidor já marca apaga a escolha.
    pub fn set_tool_access(&self, id: &str, tool: &str, access: ToolAccess) -> Result<McpServerView, AppError> {
        if !is_choosable_access(access) {
            return Err(AppError::InvalidParams(access.key().to_string()));
        }
        let default = self.tool_info(id, tool).map_or(ToolAccess::Command, |info| default_tool_access(info.read_only_hint));
        let server = self.update(id, |server| {
            if access == default {
                server.tool_access.remove(tool);
            } else {
                server.tool_access.insert(tool.to_string(), access);
            }
        })?;
        Ok(self.view(&server))
    }

    /// Fecha a conexão e conecta de novo (o processo reinicia, no stdio).
    pub async fn reconnect(self: &Arc<Self>, id: &str) -> Result<McpServerView, AppError> {
        let server = self.servers().into_iter().find(|s| s.id == id).ok_or_else(|| AppError::NotFound(id.to_string()))?;
        self.reset_connection(id).await;
        if server.enabled {
            self.connect(&server).await;
        }
        Ok(self.view(&server))
    }

    /// Servidores no formato `mcpServers` (Claude Code, Claude Desktop, VS Code), para preencher o cadastro.
    pub fn parse(&self, text: &str) -> Result<Vec<McpServerDraft>, AppError> {
        parse_server_list(text).map_err(AppError::RuleViolated)
    }

    /// Ferramentas dos servidores ligados para uma resposta. Quem ainda não conectou tem `REPLY_WAIT` para responder; quem
    /// falhou há pouco fica de fora até a próxima tentativa.
    pub async fn offered_tools(self: &Arc<Self>) -> Vec<(McpServer, Vec<ToolDefinition>)> {
        let servers: Vec<McpServer> = self.servers().into_iter().filter(|s| s.enabled).collect();
        let stale: Vec<McpServer> = servers.iter().filter(|s| self.needs_connection(&s.id)).cloned().collect();
        let _ = tokio::time::timeout(REPLY_WAIT, self.connect_all(stale)).await;
        servers
            .into_iter()
            .filter_map(|server| {
                let Some(ConnectionState::Connected(tools)) = self.state(&server.id) else { return None };
                let definitions = tools.iter().map(|info| definition(&server, info)).collect();
                Some((server, definitions))
            })
            .collect()
    }

    /// Servidor ligado dono do nome oferecido (`{prefixo}_{ferramenta}`) e o nome da ferramenta nele.
    pub fn find_tool(&self, offered_name: &str) -> Option<(McpServer, String)> {
        let (prefix, tool) = offered_name.split_once('_')?;
        let server = self.servers().into_iter().find(|s| s.enabled && s.prefix == prefix)?;
        Some((server, tool.to_string()))
    }

    /// Definição atual da ferramenta (com o acesso escolhido), se o servidor estiver conectado e a tiver.
    pub fn definition_of(&self, server: &McpServer, tool: &str) -> Option<ToolDefinition> {
        self.tool_info(&server.id, tool).map(|info| definition(server, &info))
    }

    pub async fn call(&self, server: &McpServer, tool: &str, arguments: Value) -> Result<ToolOutput, String> {
        let target = self.target(server)?;
        self.connector.call_tool(&target, tool, arguments).await
    }

    fn servers(&self) -> Vec<McpServer> {
        self.servers.lock().unwrap().clone()
    }

    fn persist(&self, servers: Vec<McpServer>) -> Result<(), AppError> {
        self.repository.save(&servers).map_err(AppError::Internal)?;
        *self.servers.lock().unwrap() = servers;
        Ok(())
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut McpServer)) -> Result<McpServer, AppError> {
        let mut servers = self.servers();
        let server = servers.iter_mut().find(|s| s.id == id).ok_or_else(|| AppError::NotFound(id.to_string()))?;
        change(server);
        let updated = server.clone();
        self.persist(servers)?;
        Ok(updated)
    }

    fn state(&self, id: &str) -> Option<ConnectionState> {
        self.states.lock().unwrap().get(id).cloned()
    }

    fn has_state(&self, id: &str) -> bool {
        self.states.lock().unwrap().contains_key(id)
    }

    fn needs_connection(&self, id: &str) -> bool {
        match self.state(id) {
            None => true,
            Some(ConnectionState::Connected(_)) => false,
            Some(ConnectionState::Failed { at, .. }) => at.elapsed() >= RETRY_AFTER,
        }
    }

    fn tool_info(&self, id: &str, tool: &str) -> Option<McpToolInfo> {
        match self.state(id)? {
            ConnectionState::Connected(tools) => tools.into_iter().find(|t| t.name == tool),
            ConnectionState::Failed { .. } => None,
        }
    }

    async fn reset_connection(&self, id: &str) {
        self.states.lock().unwrap().remove(id);
        self.connector.disconnect(id).await;
    }

    async fn connect_all(self: &Arc<Self>, servers: Vec<McpServer>) {
        let mut tasks = JoinSet::new();
        for server in servers {
            let service = self.clone();
            tasks.spawn(async move { service.connect(&server).await });
        }
        while tasks.join_next().await.is_some() {}
    }

    /// Lista as ferramentas do servidor e guarda o resultado (ou o motivo da falha).
    async fn connect(&self, server: &McpServer) {
        let listed = match self.target(server) {
            Ok(target) => self.connector.list_tools(&target).await,
            Err(error) => Err(error),
        };
        let state = match listed {
            Ok(tools) => ConnectionState::Connected(tools),
            Err(error) => {
                eprintln!("[orquestra-core] servidor MCP {} indisponível: {error}", server.name);
                ConnectionState::Failed { error, at: Instant::now() }
            }
        };
        self.states.lock().unwrap().insert(server.id.clone(), state);
    }

    /// Transporte e valores do cofre para falar com o servidor.
    fn target(&self, server: &McpServer) -> Result<McpTarget, String> {
        let mut secrets = Vec::new();
        for name in server.transport.secret_names() {
            let missing = || match locale() {
                Locale::PtBr => {
                    format!("O valor de \"{name}\" não está mais no cofre do sistema. Edite o servidor {} e informe de novo.", server.name)
                }
                Locale::En => {
                    format!("The value of \"{name}\" is no longer in the system vault. Edit the server {} and enter it again.", server.name)
                }
            };
            let value = self.secrets.get(&secret_key(&server.id, &server.transport, name))?.ok_or_else(missing)?;
            secrets.push((name.clone(), value));
        }
        Ok(McpTarget { server_id: server.id.clone(), name: server.name.clone(), transport: server.transport.clone(), secrets })
    }

    fn view(&self, server: &McpServer) -> McpServerView {
        let (status, error, tools) = match (server.enabled, self.state(&server.id)) {
            (false, _) => (McpServerStatus::Disabled, None, Vec::new()),
            (true, None) => (McpServerStatus::Pending, None, Vec::new()),
            (true, Some(ConnectionState::Failed { error, .. })) => (McpServerStatus::Failed, Some(error), Vec::new()),
            (true, Some(ConnectionState::Connected(tools))) => {
                let tools = tools
                    .iter()
                    .map(|info| McpToolView {
                        name: info.name.clone(),
                        description: info.description.clone(),
                        access: tool_access(server, &info.name, info.read_only_hint),
                        default_access: default_tool_access(info.read_only_hint),
                    })
                    .collect();
                (McpServerStatus::Connected, None, tools)
            }
        };
        McpServerView {
            id: server.id.clone(),
            name: server.name.clone(),
            prefix: server.prefix.clone(),
            enabled: server.enabled,
            transport: server.transport.clone(),
            status,
            error,
            tools,
        }
    }
}

/// Entrada do cofre de uma variável ou cabeçalho (o nome em minúsculas: `API_KEY` e `api_key` são o mesmo no Windows).
fn secret_key(server_id: &str, transport: &McpTransport, name: &str) -> String {
    format!("mcp:{server_id}:{}:{}", transport.secret_kind(), name.to_lowercase())
}

fn definition(server: &McpServer, info: &McpToolInfo) -> ToolDefinition {
    ToolDefinition {
        name: info.name.clone(),
        description: info.description.clone(),
        summary: None,
        input_schema: info.input_schema.clone(),
        access: tool_access(server, &info.name, info.read_only_hint),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use serde_json::json;

    use super::*;
    use crate::adapters::outbound::storage::memory::InMemorySecretStore;
    use crate::domain::mcp_server::{McpTransportDraft, SecretEntry};

    #[derive(Default)]
    pub(crate) struct MemoryServers(Mutex<Vec<McpServer>>);

    impl McpServerRepository for MemoryServers {
        fn load(&self) -> Vec<McpServer> {
            self.0.lock().unwrap().clone()
        }

        fn save(&self, servers: &[McpServer]) -> Result<(), String> {
            *self.0.lock().unwrap() = servers.to_vec();
            Ok(())
        }
    }

    /// Servidor de mentira: duas ferramentas (uma marcada como leitura), ou a falha pedida; anota os alvos e desconexões.
    #[derive(Default)]
    pub(crate) struct FakeConnector {
        pub failure: Mutex<Option<String>>,
        pub targets: Mutex<Vec<McpTarget>>,
        pub disconnects: AtomicUsize,
        pub calls: Mutex<Vec<(String, Value)>>,
    }

    #[async_trait]
    impl McpConnector for FakeConnector {
        async fn list_tools(&self, target: &McpTarget) -> Result<Vec<McpToolInfo>, String> {
            self.targets.lock().unwrap().push(target.clone());
            if let Some(error) = self.failure.lock().unwrap().clone() {
                return Err(error);
            }
            let tool = |name: &str, read_only_hint| McpToolInfo {
                name: name.into(),
                description: format!("faz {name}"),
                input_schema: json!({ "type": "object" }),
                read_only_hint,
            };
            Ok(vec![tool("ler_nota", true), tool("gravar_nota", false)])
        }

        async fn call_tool(&self, _: &McpTarget, name: &str, arguments: Value) -> Result<ToolOutput, String> {
            self.calls.lock().unwrap().push((name.to_string(), arguments));
            Ok(ToolOutput::text(format!("{name} ok")))
        }

        async fn disconnect(&self, _: &str) {
            self.disconnects.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(crate) fn service() -> (Arc<McpServerService>, Arc<InMemorySecretStore>, Arc<FakeConnector>, Arc<MemoryServers>) {
        let secrets = Arc::new(InMemorySecretStore::default());
        let connector = Arc::new(FakeConnector::default());
        let repository = Arc::new(MemoryServers::default());
        let service = Arc::new(McpServerService::new(repository.clone(), secrets.clone(), connector.clone()));
        (service, secrets, connector, repository)
    }

    pub(crate) fn notes_draft() -> McpServerDraft {
        McpServerDraft {
            id: None,
            name: "Notas".into(),
            transport: McpTransportDraft::Stdio {
                command: "node".into(),
                args: vec!["notas.js".into()],
                env: vec![SecretEntry { name: "NOTAS_TOKEN".into(), value: Some("t1".into()) }],
            },
        }
    }

    #[tokio::test]
    async fn saving_keeps_the_values_in_the_vault_and_connects() {
        let (service, secrets, connector, repository) = service();
        let view = service.save(notes_draft()).await.unwrap();
        assert_eq!(view.status, McpServerStatus::Connected);
        assert_eq!(view.prefix, "notas");
        assert_eq!(view.tools.iter().map(|t| (t.name.as_str(), t.access)).collect::<Vec<_>>(), [
            ("ler_nota", ToolAccess::Read),
            ("gravar_nota", ToolAccess::Command)
        ]);
        let key = format!("mcp:{}:env:notas_token", view.id);
        assert_eq!(secrets.get(&key).unwrap().as_deref(), Some("t1"));
        assert_eq!(connector.targets.lock().unwrap()[0].secrets, [("NOTAS_TOKEN".to_string(), "t1".to_string())]);
        let stored = serde_json::to_string(&repository.load()).unwrap();
        assert!(!stored.contains("t1"), "o valor não vai para o arquivo");

        // Editar sem valor mantém o guardado; tirar a variável a apaga do cofre.
        let mut edit = notes_draft();
        edit.id = Some(view.id.clone());
        let kept = SecretEntry { name: "notas_token".into(), value: None };
        edit.transport = McpTransportDraft::Stdio { command: "node".into(), args: vec![], env: vec![kept] };
        service.save(edit.clone()).await.unwrap();
        assert_eq!(secrets.get(&key).unwrap().as_deref(), Some("t1"));
        edit.transport = McpTransportDraft::Stdio { command: "node".into(), args: vec![], env: vec![] };
        service.save(edit).await.unwrap();
        assert_eq!(secrets.get(&key).unwrap(), None);
        assert!(connector.disconnects.load(Ordering::Relaxed) >= 3, "cada gravação refaz a conexão");

        service.remove(&view.id).await.unwrap();
        assert!(repository.load().is_empty());
        assert!(service.list().await.is_empty());
    }

    #[tokio::test]
    async fn a_failure_is_shown_and_retried_only_later() {
        let (service, _, connector, _) = service();
        *connector.failure.lock().unwrap() = Some("O servidor Notas encerrou.".into());
        let view = service.save(notes_draft()).await.unwrap();
        assert_eq!(view.status, McpServerStatus::Failed);
        assert_eq!(view.error.as_deref(), Some("O servidor Notas encerrou."));
        assert!(service.offered_tools().await.is_empty());
        assert_eq!(connector.targets.lock().unwrap().len(), 1, "falhou há pouco: a resposta não espera de novo");

        *connector.failure.lock().unwrap() = None;
        let view = service.reconnect(&view.id).await.unwrap();
        assert_eq!(view.status, McpServerStatus::Connected);
        assert_eq!(service.offered_tools().await[0].1.len(), 2);
    }

    #[tokio::test]
    async fn disabled_servers_offer_nothing_and_choices_change_the_access() {
        let (service, _, _, _) = service();
        let id = service.save(notes_draft()).await.unwrap().id;
        let (server, tool) = service.find_tool("notas_gravar_nota").unwrap();
        assert_eq!(tool, "gravar_nota");
        assert_eq!(service.definition_of(&server, &tool).unwrap().access, ToolAccess::Command);

        let view = service.set_tool_access(&id, "gravar_nota", ToolAccess::Read).unwrap();
        assert_eq!(view.tools[1].access, ToolAccess::Read);
        assert_eq!(view.tools[1].default_access, ToolAccess::Command);
        let (server, _) = service.find_tool("notas_gravar_nota").unwrap();
        assert_eq!(service.definition_of(&server, "gravar_nota").unwrap().access, ToolAccess::Read);
        // Voltar ao que o servidor marca apaga a escolha.
        service.set_tool_access(&id, "gravar_nota", ToolAccess::Command).unwrap();
        assert!(service.find_tool("notas_gravar_nota").unwrap().0.tool_access.is_empty());
        assert!(matches!(service.set_tool_access(&id, "gravar_nota", ToolAccess::Write), Err(AppError::InvalidParams(_))));

        let view = service.set_enabled(&id, false).await.unwrap();
        assert_eq!(view.status, McpServerStatus::Disabled);
        assert!(service.offered_tools().await.is_empty());
        assert!(service.find_tool("notas_gravar_nota").is_none());
        assert_eq!(service.set_enabled(&id, true).await.unwrap().status, McpServerStatus::Connected);
    }

    #[test]
    fn parsing_reports_with_the_rule_error() {
        let (service, _, _, _) = service();
        assert_eq!(service.parse(r#"{"mcpServers": {"a": {"command": "x"}}}"#).unwrap().len(), 1);
        assert!(matches!(service.parse("nada"), Err(AppError::RuleViolated(_))));
    }
}
