//! AGENTS.md: instruções do usuário que os LLMs recebem no prompt de sistema.
//! Há um texto global e, por provedor, a escolha entre usar o global ou um texto específico.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::domain::locale::{locale, Locale};

/// Limite de cada texto, em caracteres: instruções maiores pesam em todas as chamadas.
pub const MAX_AGENTS_MD_CHARS: usize = 64_000;

/// De onde vem o AGENTS.md de um provedor. As chaves ("global", "custom") são persistidas: não renomear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentsMdSource {
    #[default]
    Global,
    Custom,
}

/// Escolha de um provedor. O texto específico fica guardado mesmo usando o global, para voltar a ele depois.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAgentsMd {
    pub source: AgentsMdSource,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsMdSettings {
    #[serde(default)]
    pub global: String,
    /// Só provedores com escolha gravada; os demais usam o global.
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderAgentsMd>,
}

impl AgentsMdSettings {
    /// Texto que o provedor recebe: o específico, se escolhido, senão o global.
    pub fn effective_for(&self, provider_id: &str) -> &str {
        match self.providers.get(provider_id) {
            Some(choice) if choice.source == AgentsMdSource::Custom => &choice.content,
            _ => &self.global,
        }
    }
}

/// Quebras de linha do Windows viram \n e o fim fica sem espaços; acima do limite é recusado.
pub fn normalize_agents_md(content: &str) -> Result<String, String> {
    let normalized = content.replace("\r\n", "\n").trim_end().to_string();
    let length = normalized.chars().count();
    if length > MAX_AGENTS_MD_CHARS {
        return Err(match locale() {
            Locale::PtBr => format!("O AGENTS.md tem {length} caracteres; o limite é {MAX_AGENTS_MD_CHARS}."),
            Locale::En => format!("The AGENTS.md has {length} characters; the limit is {MAX_AGENTS_MD_CHARS}."),
        });
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> AgentsMdSettings {
        let mut providers = BTreeMap::new();
        providers.insert("openai".into(), ProviderAgentsMd { source: AgentsMdSource::Custom, content: "Só para o GPT".into() });
        providers.insert("anthropic".into(), ProviderAgentsMd { source: AgentsMdSource::Global, content: "guardado".into() });
        AgentsMdSettings { global: "Para todos".into(), providers }
    }

    #[test]
    fn each_provider_gets_its_choice_or_the_global_text() {
        let settings = settings();
        assert_eq!(settings.effective_for("openai"), "Só para o GPT");
        assert_eq!(settings.effective_for("anthropic"), "Para todos", "texto específico guardado, mas usando o global");
        assert_eq!(settings.effective_for("outro-provedor"), "Para todos", "sem escolha gravada");
    }

    #[test]
    fn persisted_keys_stay_stable() {
        let json = serde_json::to_value(settings()).unwrap();
        assert_eq!(json["providers"]["openai"]["source"], "custom");
        assert_eq!(json["providers"]["anthropic"]["source"], "global");
    }

    #[test]
    fn normalizes_line_endings_and_enforces_the_limit() {
        assert_eq!(normalize_agents_md("# Regras\r\n- uma\r\n\r\n").unwrap(), "# Regras\n- uma");
        assert!(normalize_agents_md(&"a".repeat(MAX_AGENTS_MD_CHARS)).is_ok());
        assert!(normalize_agents_md(&"a".repeat(MAX_AGENTS_MD_CHARS + 1)).is_err());
    }
}
