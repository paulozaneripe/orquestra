//! Fontes das ferramentas dos agentes: o que o Orquestra oferece de cada integração no servidor MCP local.
pub mod github;
pub mod projects;
pub mod github_tracker;
pub mod gitlab;
pub mod gitlab_tracker;
pub mod mcp_protocol;
pub mod mcp_servers;
pub mod youtrack;
pub mod youtrack_tracker;

use std::time::Duration;

use reqwest::Client;

/// Cliente HTTP das ferramentas. TLS nativo do Windows: respeita os certificados corporativos instalados na máquina.
pub(crate) fn http_client(timeout: Duration) -> Client {
    Client::builder().timeout(timeout).user_agent(concat!("Orquestra/", env!("CARGO_PKG_VERSION"))).build().expect("cliente HTTP")
}
