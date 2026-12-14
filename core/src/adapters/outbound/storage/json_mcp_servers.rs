//! Servidores MCP personalizados em `mcp-servers.json` na pasta de dados do app (sem os valores das variáveis e
//! cabeçalhos, que ficam no cofre do sistema).
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::json_document::JsonDocument;
use crate::application::ports::McpServerRepository;
use crate::domain::mcp_server::McpServer;

pub struct JsonMcpServerRepository(JsonDocument);

impl JsonMcpServerRepository {
    pub fn new(data_dir: PathBuf) -> Self {
        Self(JsonDocument::new(data_dir, "mcp-servers.json"))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    servers: Vec<McpServer>,
}

impl McpServerRepository for JsonMcpServerRepository {
    fn load(&self) -> Vec<McpServer> {
        self.0.load::<Stored>().servers
    }

    fn save(&self, servers: &[McpServer]) -> Result<(), String> {
        self.0.save(&Stored { servers: servers.to_vec() })
    }
}
