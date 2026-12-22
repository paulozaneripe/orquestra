use serde::{Deserialize, Serialize};

use crate::domain::effort::Effort;
use crate::domain::locale::{locale, tr, Locale};

/// Provedor e modelo iniciais de todo agente (a conversa usa o modelo escolhido no compositor).
pub const DEFAULT_AGENT_PROVIDER: &str = "demo";
pub const DEFAULT_AGENT_MODEL: &str = "demo-echo";
/// Limite de nome de agente e de fila.
pub const MAX_NAME_LENGTH: usize = 40;
/// Tamanho máximo do painel de juízes do Revisor.
pub const MAX_REVIEW_JUDGES: usize = 5;
/// Limite das instruções adicionais que o usuário dá a um agente padrão.
pub const MAX_EXTRA_INSTRUCTIONS_CHARS: usize = 32_000;
/// Título das instruções adicionais no prompt, depois das instruções do papel (no idioma em uso).
fn extra_instructions_heading() -> &'static str {
    tr("## Instruções adicionais do usuário", "## Additional instructions from the user")
}

/// Recusa de LLM próprio no Assistente (as regras de escolha repetem esse texto).
fn general_uses_composer_model() -> String {
    tr("O Assistente usa o modelo escolhido no compositor.", "The Assistant uses the model chosen in the composer.").into()
}
/// Provedor cujo modelo dá ao Testador o teste visual no navegador (Claude usando o Chrome).
const VISUAL_TESTING_PROVIDER: &str = "anthropic";

/// Fase de um agente personalizado na fila: só confere a posição dele (o comportamento segue as instruções do agente).
/// As chaves são persistidas: não renomear. `Free` (o padrão) fica em qualquer lugar, como antes desta escolha existir.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentPhase {
    #[default]
    Free,
    /// Antes do desenvolvimento, como o Planejador.
    Preparation,
    /// Com o Desenvolvedor.
    Development,
    /// Depois do desenvolvimento, com o Testador e o Revisor.
    Validation,
    /// Depois do Publicador: atua com o MR confirmado.
    PostDelivery,
}

impl AgentPhase {
    fn is_free(&self) -> bool {
        *self == AgentPhase::Free
    }

    /// Etapa na fila, na mesma escala de `AgentRole::stage` (a pós-entrega vem depois do Publicador).
    pub fn stage(self) -> Option<u8> {
        match self {
            AgentPhase::Free => None,
            AgentPhase::Preparation => Some(1),
            AgentPhase::Development => Some(2),
            AgentPhase::Validation => Some(3),
            AgentPhase::PostDelivery => Some(5),
        }
    }
}

/// Papel do agente. Define se ele entra na fila, quantos LLMs aceita e que poderes extras ganha.
/// Os valores serializados são contrato persistido: não renomear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentRole {
    /// Agente geral (Assistente): responde qualquer coisa sem delegar, fora da fila.
    General,
    Planner,
    Developer,
    Tester,
    /// Painel de juízes: vários LLMs debatem se o que foi implementado está bom.
    Reviewer,
    /// Publica o trabalho aprovado (commit, push, MR e comentário no YouTrack). Fica no fim da fila, mas só atua quando o
    /// usuário pede a publicação.
    Publisher,
    #[default]
    Custom,
}

/// Poder extra liberado conforme o papel e o LLM escolhido. Valores serializados são contrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentCapability {
    /// Testa visualmente as tarefas controlando o Chrome (Testador com Claude).
    VisualBrowserTesting,
}

/// LLM atribuído a um agente: provedor, modelo e o esforço com que ele trabalha neste agente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRef {
    pub provider_id: String,
    pub model: String,
    /// Esforço deste modelo neste agente. Agentes gravados antes do campo ficam no padrão (médio).
    #[serde(default)]
    pub effort: Effort,
}

/// De onde vem o LLM do agente: o global (o padrão) ou o escolhido só para ele. Chaves persistidas: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelSource {
    /// O LLM e o esforço globais dos agentes. No Revisor, o global é o primeiro juiz e os escolhidos são juízes extras.
    Global,
    Specific,
}

impl ModelSource {
    /// Agentes gravados antes da escolha: quem já tinha LLM fica com ele; quem não tinha passa a usar o global.
    pub fn of_saved(models: &[ModelRef]) -> ModelSource {
        if models.is_empty() {
            ModelSource::Global
        } else {
            ModelSource::Specific
        }
    }
}

impl ModelRef {
    /// Mesmo modelo, qualquer que seja o esforço: a identidade do LLM no agente.
    pub fn is_same_model(&self, other: &ModelRef) -> bool {
        self.provider_id == other.provider_id && self.model == other.model
    }
}

impl AgentRole {
    pub fn is_orchestrated(self) -> bool {
        self != AgentRole::General
    }

    /// Só atua quando o usuário pede a publicação: a execução de um pedido passa por todos os outros agentes da fila.
    pub fn acts_only_on_publish(self) -> bool {
        self == AgentRole::Publisher
    }

    /// A fila pode parar para o usuário aprovar o resultado deste agente (`ResultApproval`). O Planejador tem a aprovação do
    /// plano e o Publicador as paradas da publicação: uma segunda parada para eles duplicaria a decisão.
    pub fn has_result_approval(self) -> bool {
        matches!(self, AgentRole::Developer | AgentRole::Tester | AgentRole::Reviewer | AgentRole::Custom)
    }

    /// Etapa do papel numa fila: planejar (1) → desenvolver (2) → verificar (3, Testador e Revisor em qualquer ordem) →
    /// publicar (4). Agentes personalizados não têm etapa e entram em qualquer posição.
    pub fn stage(self) -> Option<u8> {
        match self {
            AgentRole::Planner => Some(1),
            AgentRole::Developer => Some(2),
            AgentRole::Tester | AgentRole::Reviewer => Some(3),
            AgentRole::Publisher => Some(4),
            AgentRole::General | AgentRole::Custom => None,
        }
    }

    /// Quantos LLMs o agente aceita: nenhum para o Assistente (usa o do compositor), o painel do Revisor ou um só.
    pub fn max_models(self) -> usize {
        match self {
            AgentRole::General => 0,
            AgentRole::Reviewer => MAX_REVIEW_JUDGES,
            _ => 1,
        }
    }

    /// Valida a quantidade e a repetição dos LLMs (a disponibilidade de cada um é conferida no serviço).
    pub fn validate_models(self, models: &[ModelRef]) -> Result<(), String> {
        let max = self.max_models();
        if max == 0 {
            return Err(general_uses_composer_model());
        }
        if models.len() > max && max == 1 {
            return Err(tr("Este agente usa um único LLM.", "This agent uses a single LLM.").into());
        }
        if models.len() > max {
            return Err(match locale() {
                Locale::PtBr => format!("O Revisor aceita no máximo {max} juízes."),
                Locale::En => format!("The Reviewer accepts at most {max} judges."),
            });
        }
        // Esforço diferente não torna o modelo outro juiz: a repetição conta pelo modelo.
        let has_duplicate = models.iter().enumerate().any(|(i, m)| models[..i].iter().any(|earlier| earlier.is_same_model(m)));
        if has_duplicate {
            return Err(tr("O mesmo modelo foi escolhido mais de uma vez.", "The same model was chosen more than once.").into());
        }
        Ok(())
    }

    /// Valida a escolha do agente: o específico segue as regras do papel; no global, só o Revisor guarda juízes extras
    /// (cabendo o global no painel).
    pub fn validate_model_choice(self, source: ModelSource, models: &[ModelRef]) -> Result<(), String> {
        match source {
            ModelSource::Specific => self.validate_models(models),
            ModelSource::Global if self.max_models() == 0 => Err(general_uses_composer_model()),
            ModelSource::Global if self == AgentRole::Reviewer && models.len() >= MAX_REVIEW_JUDGES => {
                let extra_judges = MAX_REVIEW_JUDGES - 1;
                Err(match locale() {
                    Locale::PtBr => format!("Com o LLM global como juiz, o Revisor aceita no máximo {extra_judges} juízes extras."),
                    Locale::En => format!("With the global LLM as a judge, the Reviewer accepts at most {extra_judges} extra judges."),
                })
            }
            ModelSource::Global if self == AgentRole::Reviewer => self.validate_models(models),
            ModelSource::Global if models.is_empty() => Ok(()),
            ModelSource::Global => {
                Err(tr("Usando o LLM global, o agente não tem LLM próprio.", "Using the global LLM, the agent has no LLM of its own.").into())
            }
        }
    }

    /// LLMs com que o agente atua: os dele (específico) ou o global; no Revisor, o global é o primeiro juiz e os dele
    /// entram como extras (sem repetir o global). Sem global definido, quem usa o global fica sem LLM.
    pub fn resolve_models(self, source: ModelSource, own: &[ModelRef], global: Option<&ModelRef>) -> Vec<ModelRef> {
        match source {
            _ if self.max_models() == 0 => Vec::new(),
            ModelSource::Specific => own.to_vec(),
            ModelSource::Global if self == AgentRole::Reviewer => {
                let extras = own.iter().filter(|m| !global.is_some_and(|g| g.is_same_model(m)));
                global.into_iter().chain(extras).take(MAX_REVIEW_JUDGES).cloned().collect()
            }
            ModelSource::Global => global.into_iter().cloned().collect(),
        }
    }

    pub fn capabilities(self, models: &[ModelRef]) -> Vec<AgentCapability> {
        let uses_claude = models.iter().any(|m| m.provider_id == VISUAL_TESTING_PROVIDER);
        if self == AgentRole::Tester && uses_claude {
            vec![AgentCapability::VisualBrowserTesting]
        } else {
            vec![]
        }
    }
}

/// Ícone do agente: o robô com um selo (símbolo + cor de fundo). Os símbolos vivem no catálogo da interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAppearance {
    /// Chave do símbolo do selo (ex.: `code`). Contrato persistido: não renomear.
    pub glyph: String,
    /// Cor de fundo do selo em `#RRGGBB`.
    pub color: String,
}

/// Cor no formato `#RRGGBB`, em maiúsculas (selo dos agentes e avatar de quem usa o Orquestra); `None` se não for uma.
pub fn normalize_hex_color(input: &str) -> Option<String> {
    let color = input.trim().to_ascii_uppercase();
    let is_hex_color = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    is_hex_color.then_some(color)
}

/// Perfil de agente: papel, instruções, aparência e modelo padrão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProfile {
    /// Identificador estável (persistido em conversas).
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    /// Legado da Fase 0 (deprecado): o chat usa o modelo do compositor e a orquestração usa os LLMs atribuídos ao agente.
    pub provider_id: String,
    /// Legado da Fase 0 (deprecado): ver `provider_id`.
    pub model: String,
    pub appearance: AgentAppearance,
    /// Agentes gravados antes deste campo eram todos personalizados.
    #[serde(default)]
    pub role: AgentRole,
    /// LLMs com que o agente atua na orquestração: um por agente, ou o painel de juízes do Revisor. Vazio = ainda não
    /// definido. Gravado (personalizados) é a escolha do agente; na visão do núcleo já vem com o global aplicado.
    #[serde(default)]
    pub models: Vec<ModelRef>,
    /// Usa o LLM global (derivado pelo núcleo, nunca gravado).
    #[serde(default, skip_deserializing, skip_serializing_if = "std::ops::Not::not")]
    pub uses_global_model: bool,
    /// LLMs escolhidos para o próprio agente (derivado, para o editor): o específico, ou os juízes extras do Revisor no global.
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub own_models: Vec<ModelRef>,
    /// Instruções que o usuário soma às do papel nos agentes padrão (derivado; gravado à parte).
    #[serde(default, skip_deserializing, skip_serializing_if = "String::is_empty")]
    pub extra_instructions: String,
    /// Limite das instruções adicionais (derivado; só nos agentes padrão, que as aceitam).
    #[serde(default, skip_deserializing, skip_serializing_if = "is_zero")]
    pub max_extra_instructions: usize,
    /// Poderes extras derivados do papel e dos LLMs (calculados pelo núcleo, nunca gravados).
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<AgentCapability>,
    /// Quantos LLMs o papel aceita (derivado pelo núcleo, nunca gravado): 0 no Assistente, o painel no Revisor, senão 1.
    #[serde(default, skip_deserializing, skip_serializing_if = "is_zero")]
    pub max_models: usize,
    /// Etapa na fila (derivada do papel, nunca gravada); ver `AgentRole::stage`.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub stage: Option<u8>,
    /// Fase na fila de um agente personalizado (os padrão têm a etapa do papel). Gravada; sem ela, `Free`.
    #[serde(default, skip_serializing_if = "AgentPhase::is_free")]
    pub phase: AgentPhase,
    /// Agentes padrão (sementes do app) não podem ser editados nem excluídos.
    #[serde(default)]
    pub is_built_in: bool,
    /// Participa da fila de orquestração (derivado do papel: só o agente geral fica fora).
    #[serde(default = "participates_by_default")]
    pub is_orchestrated: bool,
}

impl AgentProfile {
    /// Etapa na fila: a do papel nos agentes padrão, a da fase nos personalizados; `None` = em qualquer lugar.
    pub fn queue_stage(&self) -> Option<u8> {
        self.role.stage().or_else(|| self.phase.stage())
    }

    /// Instruções do agente no prompt: as do papel e, depois delas, as adicionais do usuário.
    pub fn instructions(&self) -> String {
        match self.extra_instructions.trim() {
            "" => self.system_prompt.clone(),
            extra => format!("{}\n\n{}\n{extra}", self.system_prompt, extra_instructions_heading()),
        }
    }
}

/// Instruções adicionais aparadas, dentro do limite.
pub fn normalized_extra_instructions(text: &str) -> Result<String, String> {
    let text = text.trim().to_string();
    if text.chars().count() > MAX_EXTRA_INSTRUCTIONS_CHARS {
        return Err(match locale() {
            Locale::PtBr => format!("As instruções adicionais podem ter no máximo {MAX_EXTRA_INSTRUCTIONS_CHARS} caracteres."),
            Locale::En => format!("Additional instructions can have at most {MAX_EXTRA_INSTRUCTIONS_CHARS} characters."),
        });
    }
    Ok(text)
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// Agentes gravados antes deste campo eram todos personalizados, e todo personalizado entra na fila.
fn participates_by_default() -> bool {
    AgentRole::Custom.is_orchestrated()
}

/// Dados que o usuário define ao criar ou editar um agente personalizado.
#[derive(Debug, Clone)]
pub struct AgentDraft {
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub appearance: AgentAppearance,
    /// LLM do agente personalizado (no máximo um; vazio = ainda não definido) e se ele usa o global.
    pub models: Vec<ModelRef>,
    pub model_source: ModelSource,
    pub phase: AgentPhase,
}

impl AgentDraft {
    /// Valida e normaliza (espaços nas pontas, cor em maiúsculas).
    pub fn normalized(self) -> Result<AgentDraft, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err(tr("Informe o nome do agente.", "Enter the agent's name.").into());
        }
        if name.chars().count() > MAX_NAME_LENGTH {
            return Err(match locale() {
                Locale::PtBr => format!("O nome do agente pode ter no máximo {MAX_NAME_LENGTH} caracteres."),
                Locale::En => format!("The agent's name can have at most {MAX_NAME_LENGTH} characters."),
            });
        }
        let system_prompt = self.system_prompt.trim().to_string();
        if system_prompt.is_empty() {
            return Err(tr("Descreva o que o agente faz (instruções).", "Describe what the agent does (instructions).").into());
        }
        let glyph = self.appearance.glyph.trim().to_string();
        if glyph.is_empty() || !glyph.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(tr("Escolha um ícone válido.", "Choose a valid icon.").into());
        }
        let color = normalize_hex_color(&self.appearance.color)
            .ok_or_else(|| tr("Escolha uma cor válida (#RRGGBB).", "Choose a valid color (#RRGGBB).").to_string())?;
        Ok(AgentDraft {
            name,
            description: self.description.trim().to_string(),
            system_prompt,
            appearance: AgentAppearance { glyph, color },
            models: self.models,
            model_source: self.model_source,
            phase: self.phase,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(name: &str, prompt: &str, glyph: &str, color: &str) -> AgentDraft {
        AgentDraft {
            name: name.into(),
            description: " ".into(),
            system_prompt: prompt.into(),
            appearance: AgentAppearance { glyph: glyph.into(), color: color.into() },
            models: vec![],
            model_source: ModelSource::Global,
            phase: AgentPhase::Free,
        }
    }

    fn model(provider_id: &str, model: &str) -> ModelRef {
        ModelRef { provider_id: provider_id.into(), model: model.into(), effort: Effort::default() }
    }

    #[test]
    fn model_limits_follow_the_role() {
        let opus = model("anthropic", "claude-opus-5-5");
        let gpt = model("openai", "gpt-5");
        assert!(AgentRole::General.validate_models(&[opus.clone()]).is_err());
        assert!(AgentRole::Developer.validate_models(&[opus.clone()]).is_ok());
        assert!(AgentRole::Developer.validate_models(&[opus.clone(), gpt.clone()]).is_err());
        assert!(AgentRole::Reviewer.validate_models(&[opus.clone(), gpt.clone()]).is_ok());
        assert!(AgentRole::Reviewer.validate_models(&[opus.clone(), opus.clone()]).is_err(), "juiz repetido");
        let opus_high = ModelRef { effort: Effort::from_key("high").unwrap(), ..opus.clone() };
        assert!(AgentRole::Reviewer.validate_models(&[opus.clone(), opus_high]).is_err(), "mesmo juiz com outro esforço");
        assert!(AgentRole::Reviewer.validate_models(&vec![gpt; MAX_REVIEW_JUDGES + 1]).is_err());
        assert!(AgentRole::Custom.validate_models(&[]).is_ok(), "LLM ainda não definido");
    }

    #[test]
    fn global_model_is_the_default_and_the_reviewer_adds_extra_judges() {
        let opus = model("anthropic", "claude-opus-5-5");
        let gpt = model("openai", "gpt-5");
        assert_eq!(ModelSource::of_saved(&[]), ModelSource::Global);
        assert_eq!(ModelSource::of_saved(&[opus.clone()]), ModelSource::Specific, "quem já tinha LLM fica com ele");

        let global = Some(&opus);
        assert_eq!(AgentRole::Developer.resolve_models(ModelSource::Global, &[], global), [opus.clone()]);
        assert_eq!(AgentRole::Developer.resolve_models(ModelSource::Specific, &[gpt.clone()], global), [gpt.clone()]);
        assert!(AgentRole::Developer.resolve_models(ModelSource::Global, &[], None).is_empty(), "sem global, fica sem LLM");
        assert_eq!(AgentRole::Reviewer.resolve_models(ModelSource::Global, &[gpt.clone(), opus.clone()], global), [opus.clone(), gpt.clone()]);
        assert_eq!(AgentRole::Reviewer.resolve_models(ModelSource::Global, &[gpt.clone()], None), [gpt.clone()]);
        assert!(AgentRole::General.resolve_models(ModelSource::Global, &[], global).is_empty(), "o Assistente usa o compositor");

        assert!(AgentRole::Developer.validate_model_choice(ModelSource::Global, &[]).is_ok());
        assert!(AgentRole::Developer.validate_model_choice(ModelSource::Global, &[gpt.clone()]).is_err());
        assert!(AgentRole::Reviewer.validate_model_choice(ModelSource::Global, &[gpt.clone()]).is_ok());
        let extras: Vec<ModelRef> = (0..MAX_REVIEW_JUDGES).map(|i| model("openai", &format!("gpt-{i}"))).collect();
        assert!(AgentRole::Reviewer.validate_model_choice(ModelSource::Global, &extras).is_err(), "o global ocupa uma vaga");
        assert!(AgentRole::General.validate_model_choice(ModelSource::Global, &[]).is_err());
    }

    #[test]
    fn extra_instructions_come_after_the_role_instructions() {
        let mut agent = crate::adapters::outbound::seed::default_agents().remove(1);
        assert_eq!(agent.instructions(), agent.system_prompt);
        agent.extra_instructions = "Escreva os planos em tópicos curtos.".into();
        let instructions = agent.instructions();
        assert!(instructions.starts_with(&agent.system_prompt));
        assert!(instructions.ends_with("## Instruções adicionais do usuário\nEscreva os planos em tópicos curtos."));
        assert_eq!(normalized_extra_instructions("  oi \n").unwrap(), "oi");
        assert!(normalized_extra_instructions(&"a".repeat(MAX_EXTRA_INSTRUCTIONS_CHARS + 1)).is_err());
    }

    #[test]
    fn heading_and_rules_follow_the_english_language() {
        use crate::domain::locale::with_locale;
        let mut agent = crate::adapters::outbound::seed::default_agents().remove(1);
        agent.extra_instructions = "Short bullet points.".into();
        assert!(with_locale(Locale::En, || agent.instructions()).ends_with("## Additional instructions from the user\nShort bullet points."));
        let gpt = model("openai", "gpt-5.5");
        let error = with_locale(Locale::En, || AgentRole::Reviewer.validate_models(&vec![gpt; MAX_REVIEW_JUDGES + 1]).unwrap_err());
        assert_eq!(error, format!("The Reviewer accepts at most {MAX_REVIEW_JUDGES} judges."));
        let error = with_locale(Locale::En, || draft(" ", "x", "code", "#000000").normalized().unwrap_err());
        assert_eq!(error, "Enter the agent's name.");
    }

    #[test]
    fn agents_saved_before_effort_keep_working_with_the_default() {
        let old: ModelRef = serde_json::from_str(r#"{"providerId":"openai","model":"gpt-5"}"#).unwrap();
        assert_eq!(old.effort, Effort::default());
        let saved = serde_json::to_value(ModelRef { effort: Effort::from_key("high").unwrap(), ..old }).unwrap();
        assert_eq!(saved["effort"], "high");
    }

    #[test]
    fn only_tester_with_claude_gains_visual_testing() {
        let claude = [model("anthropic", "claude-sonnet-5-5")];
        let gpt = [model("openai", "gpt-5")];
        assert_eq!(AgentRole::Tester.capabilities(&claude), [AgentCapability::VisualBrowserTesting]);
        assert!(AgentRole::Tester.capabilities(&gpt).is_empty());
        assert!(AgentRole::Developer.capabilities(&claude).is_empty());
    }

    #[test]
    fn draft_is_validated_and_normalized() {
        let ok = draft("  Testador ", " Escreve testes ", "test-pipe", "#bf3989").normalized().unwrap();
        assert_eq!(ok.name, "Testador");
        assert_eq!(ok.system_prompt, "Escreve testes");
        assert_eq!(ok.description, "");
        assert_eq!(ok.appearance.color, "#BF3989");

        assert!(draft(" ", "x", "code", "#000000").normalized().is_err());
        assert!(draft("A", " ", "code", "#000000").normalized().is_err());
        assert!(draft("A", "x", "Code!", "#000000").normalized().is_err());
        assert!(draft("A", "x", "code", "azul").normalized().is_err());
        assert!(draft(&"a".repeat(41), "x", "code", "#000000").normalized().is_err());
    }
}
