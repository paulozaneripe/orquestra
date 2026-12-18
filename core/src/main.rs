//! orquestra-core: núcleo do Orquestra.
//! Raiz de composição: cria os adaptadores, injeta nos casos de uso e inicia o servidor JSON-RPC.
mod adapters;
mod application;
mod domain;

use std::path::PathBuf;
use std::sync::Arc;

use adapters::inbound::jsonrpc::{run_writer, CoreServices, JsonRpcEventPublisher, JsonRpcServer, OutboundWriter};
use adapters::inbound::{cli_hooks, mcp_http};
use adapters::outbound::child_processes;
use adapters::outbound::credential_verifier::HttpCredentialVerifier;
use adapters::outbound::git_cli::CliGitToolkit;
use adapters::outbound::git_workspace::GitRepositoryWorkspace;
use adapters::outbound::providers::{all_providers, demo_provider_enabled};
use adapters::outbound::secrets::KeyringSecretStore;
use adapters::outbound::seed::default_agents;
use adapters::outbound::storage::json_agents::JsonAgentRepository;
use adapters::outbound::storage::json_agents_md::JsonAgentsMdRepository;
use adapters::outbound::storage::json_mcp_servers::JsonMcpServerRepository;
use adapters::outbound::storage::json_preferences::JsonPreferencesRepository;
use adapters::outbound::storage::json_setup::JsonSetupRepository;
use adapters::outbound::storage::sqlite_conversations::SqliteConversationRepository;
use adapters::outbound::tools::github::GithubTools;
use adapters::outbound::tools::github_tracker::GithubMergeRequestTracker;
use adapters::outbound::tools::gitlab::GitlabTools;
use adapters::outbound::tools::gitlab_tracker::GitlabMergeRequestTracker;
use adapters::outbound::tools::mcp_servers::McpServerConnector;
use adapters::outbound::tools::youtrack_tracker::YoutrackIssueTracker;
use adapters::outbound::tools::youtrack::YoutrackTools;
use application::agent_service::AgentService;
use application::app_tools::AppTools;
use application::agents_md_service::AgentsMdService;
use application::attachment_service::AttachmentService;
use application::catalog_service::CatalogService;
use application::chat_service::ChatService;
use application::changes_service::ChangesService;
use application::mcp_server_service::McpServerService;
use application::merge_request_service::MergeRequestService;
use application::run_overview_service::RunOverviewService;
use application::preferences_service::PreferencesService;
use application::task_service::TaskService;
use application::repository_service::RepositoryService;
use application::setup_service::SetupService;
use application::ports::HOOK_SUBCOMMAND;
use application::tool_hub::ToolHub;

/// Pasta de dados do app, recebida do Electron (`--data-dir <pasta>`); sem ela, usa a pasta atual.
fn data_dir_from_args() -> PathBuf {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--data-dir")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            eprintln!("[orquestra-core] --data-dir não informado; usando a pasta atual");
            PathBuf::from(".")
        })
}

/// Idioma do Windows, recebido do Electron (`ORQUESTRA_SYSTEM_LOCALE`, ex.: `pt-BR`); sem ele, português.
fn system_locale() -> domain::locale::Locale {
    std::env::var("ORQUESTRA_SYSTEM_LOCALE").map(|tag| domain::locale::Locale::from_system_tag(&tag)).unwrap_or_default()
}

/// Banco do histórico de conversas, na pasta de dados do app.
const HISTORY_FILE: &str = "orquestra.db";

#[tokio::main]
async fn main() {
    // `orquestra-core hook <url>`: o mesmo executável roda como hook das CLIs dos agentes, sem subir o núcleo.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(HOOK_SUBCOMMAND) {
        cli_hooks::run_hook_command(args.get(2).map(String::as_str).unwrap_or_default()).await;
        return;
    }
    // Antes de qualquer CLI ou git: tudo o que o núcleo criar termina junto com ele.
    child_processes::end_with_core();
    let (out, rx) = OutboundWriter::channel();
    let writer = tokio::spawn(run_writer(rx));

    let secrets = Arc::new(KeyringSecretStore);
    let events = Arc::new(JsonRpcEventPublisher(out.clone()));

    let data_dir = data_dir_from_args();
    // Antes de tudo: agentes, filas, erros e prompts já nascem no idioma escolhido.
    let preferences = PreferencesService::new(Arc::new(JsonPreferencesRepository::new(data_dir.clone())), system_locale());
    let catalog = Arc::new(CatalogService::new(all_providers(&data_dir, demo_provider_enabled())).with_events(events.clone()));
    // Descobre os modelos de cada conta conectada sem atrasar a abertura; a interface recebe catalog.updated.
    tokio::spawn({
        let catalog = catalog.clone();
        async move { catalog.refresh_all().await }
    });
    let agents = Arc::new(AgentService::new(default_agents, catalog.clone(), Arc::new(JsonAgentRepository::new(data_dir.clone()))));
    let agents_md = Arc::new(AgentsMdService::new(catalog.clone(), Arc::new(JsonAgentsMdRepository::new(data_dir.clone()))));
    // Sem histórico confiável o núcleo não sobe: melhor a interface mostrar "offline" do que perder conversas em silêncio.
    let database = data_dir.join(HISTORY_FILE);
    let repository = match SqliteConversationRepository::open(&database) {
        Ok(repository) => Arc::new(repository),
        Err(error) => {
            eprintln!("[orquestra-core] histórico indisponível ({}): {error}", database.display());
            std::process::exit(1);
        }
    };
    let mcp_servers = Arc::new(McpServerService::new(
        Arc::new(JsonMcpServerRepository::new(data_dir.clone())),
        secrets.clone(),
        Arc::new(McpServerConnector::new()),
    ));
    // Os servidores personalizados ligados conectam em segundo plano: a primeira vez pode baixar o pacote (npx, uvx).
    tokio::spawn({
        let mcp_servers = mcp_servers.clone();
        async move { mcp_servers.warm_up().await }
    });
    let setup = Arc::new(SetupService::new(
        Arc::new(JsonSetupRepository::new(data_dir.clone())),
        secrets,
        Arc::new(CliGitToolkit),
        Arc::new(HttpCredentialVerifier::new()),
        catalog.clone(),
    ));
    // As chamadas de ferramenta ficam no mesmo banco do histórico, ao lado das mensagens.
    let tools = Arc::new(
        ToolHub::new(
            vec![Arc::new(GitlabTools::new()), Arc::new(GithubTools::new()), Arc::new(YoutrackTools::new())],
            setup.clone(),
            events.clone(),
        )
            .with_custom_servers(mcp_servers.clone())
            .with_app_tools(Arc::new(AppTools::new(agents.clone(), mcp_servers.clone(), events.clone())))
            .with_call_log(repository.clone()),
    );
    // Sem o servidor de ferramentas o chat continua, só com texto.
    match mcp_http::start(tools.clone()).await {
        Ok(address) => tools.serve_at(address),
        Err(error) => eprintln!("[orquestra-core] {error}; os agentes ficam sem ferramentas"),
    }
    // O mesmo banco guarda conversas e anexos: vincular o anexo à mensagem acontece na mesma transação.
    let repositories =
        Arc::new(RepositoryService::new(setup.clone(), Arc::new(GitRepositoryWorkspace)).with_git_config_dir(data_dir.join("git")));
    let merge_requests = Arc::new(MergeRequestService::new(
        repository.clone(),
        setup.clone(),
        vec![Arc::new(GitlabMergeRequestTracker::new()), Arc::new(GithubMergeRequestTracker::new())],
    ));
    let chat = ChatService::new(catalog.clone(), agents.clone(), agents_md.clone(), repository.clone(), repository.clone(), events, tools.clone())
        .with_repositories(repositories.clone())
        .with_merge_requests(merge_requests.clone());
    let changes = ChangesService::new(repository.clone(), repositories.clone());
    let tasks = TaskService::new(repository.clone(), setup.clone(), Arc::new(YoutrackIssueTracker::new()));
    let run_overview = RunOverviewService::new(repository.clone());
    let attachments = AttachmentService::new(repository);
    match chat.close_interrupted_replies() {
        Ok(0) => {}
        Ok(count) => eprintln!("[orquestra-core] {count} resposta(s) interrompida(s) no último encerramento marcada(s) como cancelada(s)"),
        Err(error) => eprintln!("[orquestra-core] {error:?}"),
    }
    match chat.adopt_conversations_of_missing_queues() {
        Ok(0) => {}
        Ok(count) => eprintln!("[orquestra-core] {count} conversa(s) de fila excluída(s) passaram para a fila Padrão"),
        Err(error) => eprintln!("[orquestra-core] {error:?}"),
    }
    match attachments.discard_all_pending() {
        Ok(0) => {}
        Ok(count) => eprintln!("[orquestra-core] {count} anexo(s) nunca enviado(s) removido(s)"),
        Err(error) => eprintln!("[orquestra-core] {error:?}"),
    }

    eprintln!("[orquestra-core] v{} pronto (protocolo JSON-RPC via stdio)", env!("CARGO_PKG_VERSION"));
    Arc::new(JsonRpcServer::new(CoreServices {
        chat,
        catalog,
        agents,
        agents_md,
        attachments,
        setup,
        tools,
        mcp_servers,
        repositories,
        merge_requests,
        changes,
        tasks,
        run_overview,
        preferences,
    }, out))
        .serve()
        .await;

    eprintln!("[orquestra-core] stdin fechado, encerrando");
    writer.abort();
}
