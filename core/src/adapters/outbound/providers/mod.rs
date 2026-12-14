use std::path::Path;
use std::sync::Arc;

use crate::application::ports::LlmProvider;

pub mod claude_code;
mod cli;
pub mod codex;
pub mod demo;

/// Liga o provedor de demonstração (Eco) no núcleo: só os testes e as capturas de tela o usam, quem usa o app não o vê.
pub const DEMO_PROVIDER_ENV: &str = "ORQUESTRA_DEMO_PROVIDER";

/// Todos os provedores registrados, na ordem exibida. Os ids são contrato persistido (conversas e agentes): não renomear.
/// Claude e GPT rodam pelas CLIs oficiais, com a assinatura do usuário; o Codex guarda o login dele em `data_dir`. O de
/// demonstração vem primeiro, só com `with_demo`.
pub fn all_providers(data_dir: &Path, with_demo: bool) -> Vec<Arc<dyn LlmProvider>> {
    let demo: Option<Arc<dyn LlmProvider>> = with_demo.then(|| Arc::new(demo::DemoProvider) as Arc<dyn LlmProvider>);
    demo.into_iter()
        .chain([
            Arc::new(claude_code::ClaudeCodeProvider::new(data_dir)) as Arc<dyn LlmProvider>,
            Arc::new(codex::CodexProvider::new(data_dir)),
        ])
        .collect()
}

/// Se o núcleo sobe com o provedor de demonstração (`ORQUESTRA_DEMO_PROVIDER=1`).
pub fn demo_provider_enabled() -> bool {
    std::env::var(DEMO_PROVIDER_ENV).is_ok_and(|value| value == "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_provider_only_comes_when_asked_for() {
        let data_dir = std::env::temp_dir().join("orquestra-testes");
        let ids = |with_demo| all_providers(&data_dir, with_demo).iter().map(|p| p.id().to_string()).collect::<Vec<_>>();
        assert!(!ids(false).contains(&"demo".to_string()), "quem usa o app não vê o Eco");
        assert_eq!(ids(true).first().map(String::as_str), Some("demo"));
        assert_eq!(ids(true).len(), ids(false).len() + 1);
    }
}
