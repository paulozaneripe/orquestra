//! Esforço de raciocínio pedido ao modelo e modo de permissão das ações dos agentes.
use serde::{Deserialize, Serialize};

use crate::domain::locale::{locale, Locale};

/// Quanto o modelo pensa antes de responder: o nome do nível na CLI ("low", "xhigh", "ultra"). Não é uma lista fechada:
/// cada provedor informa, modelo a modelo, os níveis que aceita (`ModelInfo::effort_levels`), e um nível novo de uma CLI
/// passa a valer sem mudar o código. O nome gravado é contrato (banco, agents.json, interface): não renomear.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Effort(String);

/// Níveis conhecidos, do menor para o maior: a base da escala (`EffortScale`). "none" e "minimal" são de modelos
/// antigos da OpenAI; os níveis novos das CLIs entram na escala sem precisar estar aqui.
pub const KNOWN_EFFORTS: [&str; 8] = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"];
/// O padrão das conversas e agentes novos.
const DEFAULT_EFFORT: &str = "medium";
/// O menor nível das CLIs atuais: teste de conexão e tarefas curtas.
const LOW_EFFORT: &str = "low";

impl Effort {
    /// Nome válido de nível: minúsculas, dígitos, `-` e `_`, até 32 caracteres (ele vai como argumento das CLIs).
    pub fn from_key(key: &str) -> Option<Self> {
        let is_valid_char = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
        let is_valid = !key.is_empty() && key.len() <= 32 && key.bytes().all(is_valid_char);
        is_valid.then(|| Self(key.to_string()))
    }

    /// Os níveis válidos da lista, na ordem dada (os inválidos ficam de fora).
    pub fn list(keys: &[&str]) -> Vec<Self> {
        keys.iter().filter_map(|key| Self::from_key(key)).collect()
    }

    pub fn low() -> Self {
        Self(LOW_EFFORT.into())
    }

    pub fn key(&self) -> &str {
        &self.0
    }
}

impl Default for Effort {
    fn default() -> Self {
        Self(DEFAULT_EFFORT.into())
    }
}

impl TryFrom<String> for Effort {
    type Error = String;

    fn try_from(key: String) -> Result<Self, Self::Error> {
        Self::from_key(&key).ok_or_else(|| match locale() {
            Locale::PtBr => format!("Nível de esforço inválido: {key:?}."),
            Locale::En => format!("Invalid effort level: {key:?}."),
        })
    }
}

impl From<Effort> for String {
    fn from(effort: Effort) -> Self {
        effort.0
    }
}

/// Um nível da escala, com a explicação da CLI (em inglês) quando ela dá uma.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffortScaleLevel {
    pub key: Effort,
    pub description: Option<String>,
}

/// Todos os níveis, do menor para o maior: os conhecidos e os que as CLIs informam. As CLIs listam do menor para o
/// maior, então um nível novo entra logo depois do nível que vem antes dele na lista da CLI. É a régua do "nível mais
/// próximo" quando o modelo não aceita o nível pedido, e a interface usa a mesma ordem para os nomes e as cores.
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub struct EffortScale {
    levels: Vec<EffortScaleLevel>,
}

impl Default for EffortScale {
    fn default() -> Self {
        Self { levels: Effort::list(&KNOWN_EFFORTS).into_iter().map(|key| EffortScaleLevel { key, description: None }).collect() }
    }
}

impl EffortScale {
    /// Acrescenta os níveis de um modelo (na ordem da CLI) que a escala ainda não tem, e as explicações que faltam.
    pub fn learn(&mut self, levels: &[Effort], descriptions: &[(Effort, String)]) {
        let mut previous: Option<usize> = None;
        for (index, level) in levels.iter().enumerate() {
            let at = match self.position(level) {
                Some(at) => at,
                None => {
                    // Sem nível anterior conhecido, entra antes do próximo que a escala já tem.
                    let next_known = || levels[index + 1..].iter().find_map(|later| self.position(later));
                    let at = previous.map(|p| p + 1).or_else(next_known).unwrap_or(self.levels.len());
                    self.levels.insert(at, EffortScaleLevel { key: level.clone(), description: None });
                    at
                }
            };
            if self.levels[at].description.is_none() {
                self.levels[at].description = descriptions.iter().find(|(key, _)| key == level).map(|(_, text)| text.clone());
            }
            previous = Some(at);
        }
    }

    #[cfg(test)]
    fn levels(&self) -> &[EffortScaleLevel] {
        &self.levels
    }

    fn position(&self, effort: &Effort) -> Option<usize> {
        self.levels.iter().position(|level| &level.key == effort)
    }

    /// O nível aceito pelo modelo mais perto do pedido (no empate, o mais alto). Um pedido fora da escala (nível que
    /// nenhuma CLI informa mais) conta como o padrão. `None` quando o modelo não tem esse controle: o pedido vai sem
    /// esforço e o provedor usa o padrão dele.
    pub fn closest_supported(&self, requested: &Effort, supported: &[Effort]) -> Option<Effort> {
        if supported.contains(requested) {
            return Some(requested.clone());
        }
        let target = self.position(requested).or_else(|| self.position(&Effort::default()))? as isize;
        supported
            .iter()
            .filter_map(|level| self.position(level).map(|at| (at as isize, level)))
            .min_by_key(|(at, _)| ((at - target).abs(), std::cmp::Reverse(*at)))
            .map(|(_, level)| level.clone())
            .or_else(|| supported.first().cloned())
    }
}

/// Até onde os agentes da conversa agem sem perguntar. Vale para todos os agentes (e LLMs) da conversa; quem aplica
/// são as ferramentas (MCP, git, agentes de linha de comando). Os valores serializados são contrato: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionMode {
    /// Toda ação que altera algo pede aprovação; consultas passam direto (regra em `domain/tools.rs`).
    Ask,
    /// Edições de arquivo passam direto; o resto pede aprovação.
    AcceptEdits,
    /// Os agentes só consultam e planejam: nenhuma ação de escrita é executada.
    Plan,
    /// Tudo o que é local roda sem perguntar (commit e push inclusive); publicar no GitLab ou no YouTrack ainda pede.
    #[default]
    BypassPermissions,
}

impl PermissionMode {
    pub const ALL: [PermissionMode; 4] = [PermissionMode::Ask, PermissionMode::AcceptEdits, PermissionMode::Plan, PermissionMode::BypassPermissions];

    pub fn key(self) -> &'static str {
        match self {
            PermissionMode::Ask => "ask",
            PermissionMode::AcceptEdits => "acceptEdits",
            PermissionMode::Plan => "plan",
            PermissionMode::BypassPermissions => "bypassPermissions",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(keys: &[&str]) -> Vec<Effort> {
        Effort::list(keys)
    }

    fn effort(key: &str) -> Effort {
        Effort::from_key(key).unwrap()
    }

    #[test]
    fn picks_the_closest_level_the_model_accepts() {
        let scale = EffortScale::default();
        let closest = |requested: &str, supported: &[&str]| scale.closest_supported(&effort(requested), &levels(supported)).map(String::from);
        assert_eq!(closest("medium", &["low", "medium", "high"]).as_deref(), Some("medium"));
        assert_eq!(closest("max", &["low", "medium", "high", "xhigh"]).as_deref(), Some("xhigh"));
        assert_eq!(closest("ultra", &["low", "medium", "high", "xhigh", "max"]).as_deref(), Some("max"), "modelo sem ultra fica no máximo");
        assert_eq!(closest("low", &["medium", "high", "xhigh"]).as_deref(), Some("medium"));
        assert_eq!(closest("medium", &["low", "high"]).as_deref(), Some("high"), "empate fica com o mais alto");
        assert_eq!(closest("high", &[]), None);
        assert_eq!(closest("sumiu", &["low", "medium", "high"]).as_deref(), Some("medium"), "fora da escala conta como o padrão");
    }

    #[test]
    fn new_levels_from_a_cli_enter_the_scale_in_its_order() {
        let mut scale = EffortScale::default();
        let described = vec![(effort("hyper"), "Beyond ultra".to_string())];
        scale.learn(&levels(&["low", "medium", "max", "ultra", "hyper"]), &described);
        scale.learn(&levels(&["turbo", "low"]), &[]);
        scale.learn(&levels(&["high", "steady", "xhigh"]), &[]);
        let order: Vec<&str> = scale.levels().iter().map(|level| level.key.key()).collect();
        assert_eq!(order, ["none", "minimal", "turbo", "low", "medium", "high", "steady", "xhigh", "max", "ultra", "hyper"]);
        assert_eq!(scale.levels().last().unwrap().description.as_deref(), Some("Beyond ultra"));
        assert_eq!(scale.closest_supported(&effort("hyper"), &levels(&["low", "max"])), Some(effort("max")));
        assert_eq!(scale.closest_supported(&effort("ultra"), &levels(&["max", "hyper"])), Some(effort("hyper")), "empate fica com o mais alto");
    }

    #[test]
    fn only_safe_names_are_levels() {
        assert!(Effort::from_key("xhigh").is_some());
        assert!(Effort::from_key("x_high-2").is_some());
        for invalid in ["", "XHigh", "high effort", "\"--model x\"", "a".repeat(33).as_str()] {
            assert!(Effort::from_key(invalid).is_none(), "{invalid}");
        }
        assert!(serde_json::from_value::<Effort>(serde_json::json!("Ultra")).is_err());
    }

    #[test]
    fn keys_match_the_serialization() {
        for key in KNOWN_EFFORTS {
            let effort = effort(key);
            assert_eq!(serde_json::to_value(&effort).unwrap(), key);
            assert_eq!(serde_json::from_value::<Effort>(serde_json::json!(key)).unwrap(), effort);
        }
        for mode in PermissionMode::ALL {
            assert_eq!(serde_json::to_value(mode).unwrap(), mode.key());
            assert_eq!(PermissionMode::from_key(mode.key()), Some(mode));
        }
        assert_eq!(Effort::default(), effort("medium"));
        assert_eq!(PermissionMode::default(), PermissionMode::BypassPermissions);
    }
}
