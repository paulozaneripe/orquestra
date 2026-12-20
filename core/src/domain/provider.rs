use serde::Serialize;

use crate::domain::effort::Effort;

/// Situação de um provedor para uso na UI. Os valores serializados são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderStatus {
    /// Pronto para conversar.
    Ready,
    /// Implementado, mas falta a conta do usuário (CLI não instalada ou sem login).
    NeedsConfiguration,
}

impl ProviderStatus {
    pub fn is_usable(self) -> bool {
        self == ProviderStatus::Ready
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    /// Linha do modelo para agrupar na interface ("Claude Fable", "GPT sol"). Cada provedor define a sua regra.
    pub family: String,
    /// Rótulo curto dentro da família ("5.2"); vazio quando o modelo é a família inteira.
    pub version: String,
    /// Janela de contexto (tokens de entrada), quando o provedor informa ou a documentação do modelo é conhecida.
    pub context_window: Option<u64>,
    /// Níveis de esforço que o modelo aceita, do menor para o maior; vazio = o modelo não tem esse controle.
    pub effort_levels: Vec<Effort>,
    /// Explicação de cada nível, quando a CLI dá uma. Vai para a interface pela escala (`EffortScale`), não por modelo.
    #[serde(skip)]
    pub effort_descriptions: Vec<(Effort, String)>,
    /// Pequeno e barato (`LlmProvider::utility_models`): o chat livre começa no primeiro deles. Quem marca é o catálogo.
    pub is_small: bool,
}

impl ModelInfo {
    /// Modelo sozinho na sua família.
    pub fn new(id: &str, name: &str) -> Self {
        Self::in_family(id, name, name, "")
    }

    pub fn in_family(id: &str, name: &str, family: &str, version: &str) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            family: family.into(),
            version: version.into(),
            context_window: None,
            effort_levels: Vec::new(),
            effort_descriptions: Vec::new(),
            is_small: false,
        }
    }

    pub fn with_limits(mut self, context_window: Option<u64>, effort_levels: Vec<Effort>) -> Self {
        self.context_window = context_window;
        self.effort_levels = effort_levels;
        self
    }

    /// Mesmo modelo com outros níveis de esforço (lidos da CLI).
    pub fn with_effort_levels(mut self, effort_levels: Vec<Effort>) -> Self {
        self.effort_levels = effort_levels;
        self
    }

    pub fn with_effort_descriptions(mut self, descriptions: Vec<(Effort, String)>) -> Self {
        self.effort_descriptions = descriptions;
        self
    }

    /// Separa a versão do nome: as palavras que começam com dígito são a versão, o resto é a família
    /// ("Claude Opus 4.5" → família "Claude Opus", versão "4.5"; "Claude 3.5 Sonnet" → "Claude Sonnet", "3.5").
    pub fn from_display_name(id: &str, name: &str) -> Self {
        let (version, family): (Vec<&str>, Vec<&str>) = name.split_whitespace().partition(|w| w.starts_with(|c: char| c.is_ascii_digit()));
        if version.is_empty() || family.is_empty() {
            return Self::new(id, name);
        }
        Self::in_family(id, name, &family.join(" "), &version.join(" "))
    }
}

/// Primeiro modelo (a lista vem do mais novo para o mais antigo) cuja família começa por um dos prefixos,
/// na ordem de preferência dada. Compara sem diferenciar maiúsculas.
pub fn first_model_in_families(models: &[ModelInfo], family_prefixes: &[&str]) -> Option<String> {
    family_prefixes.iter().find_map(|prefix| {
        let prefix = prefix.to_lowercase();
        models.iter().find(|m| m.family.to_lowercase().starts_with(&prefix)).map(|m| m.id.clone())
    })
}

/// Todos os modelos das famílias dadas, na ordem do catálogo (ex.: os modelos pequenos e baratos de uma conta).
pub fn models_in_families(models: &[ModelInfo], family_prefixes: &[&str]) -> Vec<String> {
    let prefixes: Vec<String> = family_prefixes.iter().map(|prefix| prefix.to_lowercase()).collect();
    models.iter().filter(|m| prefixes.iter().any(|prefix| m.family.to_lowercase().starts_with(prefix))).map(|m| m.id.clone()).collect()
}

/// Conta logada numa CLI: quem é e o plano da assinatura (como a CLI o chama, ex.: "max", "plus"), quando ela informa.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAccount {
    pub email: Option<String>,
    pub plan: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    /// Identificador estável (persistido em conversas e agentes).
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub status: ProviderStatus,
    /// O que falta para a conta ficar pronta (instalar a CLI, fazer login); pronta, nada.
    pub status_detail: Option<String>,
    /// Conta logada, com a conta pronta e quando a CLI informa quem é.
    pub account: Option<ProviderAccount>,
    /// Usa a conta do usuário numa CLI oficial. Provedores internos, como a demonstração, não usam e por isso não
    /// aparecem na configuração de provedores.
    pub requires_account: bool,
    pub models: Vec<ModelInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_family_and_version_from_display_name() {
        let opus = ModelInfo::from_display_name("claude-opus-4-5", "Claude Opus 4.5");
        assert_eq!((opus.family.as_str(), opus.version.as_str()), ("Claude Opus", "4.5"));
        let old = ModelInfo::from_display_name("claude-3-5-sonnet", "Claude 3.5 Sonnet");
        assert_eq!((old.family.as_str(), old.version.as_str()), ("Claude Sonnet", "3.5"));
        let alone = ModelInfo::from_display_name("eco", "Eco (local)");
        assert_eq!((alone.family.as_str(), alone.version.as_str()), ("Eco (local)", ""));
    }
}
