//! Filas de orquestração: a sequência de agentes que atua num chat.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::domain::agent::{AgentProfile, AgentRole, MAX_NAME_LENGTH};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::{PlanSignal, ResultSignal};
use crate::domain::tools::PublishingApproval;

/// Id da fila padrão. Contrato persistido (conversas apontam para ele): não renomear.
pub const DEFAULT_QUEUE_ID: &str = "default";
/// Nome da fila padrão no idioma em uso (não é gravado: a fila é identificada pelo id).
pub fn default_queue_name() -> &'static str {
    tr("Padrão", "Default")
}
/// Nome da fila criada a partir da ordem única de versões anteriores (gravado no idioma em uso na migração).
pub fn migrated_queue_name() -> &'static str {
    tr("Minha fila", "My queue")
}

/// Quando a fila pede ao usuário a aprovação do plano. As chaves são persistidas: não renomear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanApproval {
    /// O plano segue sem o usuário; uma dúvida fica com a opção que o Planejador recomendou.
    Never,
    /// Segue sem o usuário se o Planejador terminar sem dúvidas para ele (`PlanSignal::Ready`).
    WhenInDoubt,
    /// A fila para depois de todo plano.
    #[default]
    Always,
}

impl PlanApproval {
    /// O plano terminado segue sem esperar o usuário: a fila nunca pede, ou só pede com dúvidas e o Planejador não tem.
    pub fn approves_by_itself(self, signal: PlanSignal) -> bool {
        match self {
            PlanApproval::Never => true,
            PlanApproval::WhenInDoubt => signal == PlanSignal::Ready,
            PlanApproval::Always => false,
        }
    }
}

/// Como a publicação acontece depois da aprovação do trabalho. As chaves são persistidas: não renomear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PublicationMode {
    /// O Publicador começa sozinho e as escritas no GitLab e no YouTrack seguem o modo de permissão da conversa.
    Automatic,
    /// A fila espera o usuário clicar em Publicar; depois, como na automática.
    #[default]
    OnClick,
    /// O Publicador começa sozinho, mas cada escrita no GitLab e no YouTrack (o MR, o comentário) espera a aprovação do
    /// usuário, em qualquer modo de permissão.
    ApproveEachStep,
}

impl PublicationMode {
    /// A publicação começa sozinha quando a execução termina pronta para publicar (`Run::can_deliver`).
    pub fn starts_by_itself(self) -> bool {
        matches!(self, PublicationMode::Automatic | PublicationMode::ApproveEachStep)
    }

    /// Quando as escritas no GitLab e no YouTrack dos agentes da fila pedem aprovação.
    pub fn publishing_approval(self) -> PublishingApproval {
        match self {
            PublicationMode::ApproveEachStep => PublishingApproval::Always,
            PublicationMode::Automatic | PublicationMode::OnClick => PublishingApproval::ByPermissionMode,
        }
    }
}

/// Quando a fila pede ao usuário a aprovação do resultado de um agente que não é o Planejador nem o Publicador
/// (`AgentRole::has_result_approval`). As chaves são persistidas: não renomear. O padrão é `Never`, o comportamento de
/// antes desta escolha existir: filas gravadas sem ela andam como andavam.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResultApproval {
    /// O próximo agente começa sem esperar o usuário.
    #[default]
    Never,
    /// Segue sozinho se o agente terminar pronto (`ResultSignal::Ready`); com dúvida, espera o usuário.
    WhenInDoubt,
    /// A fila para depois de todo resultado do agente.
    Always,
}

impl ResultApproval {
    /// O resultado segue sem esperar o usuário: a fila nunca pede, ou só pede com dúvidas e o agente não tem.
    pub fn approves_by_itself(self, signal: ResultSignal) -> bool {
        match self {
            ResultApproval::Never => true,
            ResultApproval::WhenInDoubt => signal == ResultSignal::Ready,
            ResultApproval::Always => false,
        }
    }
}

/// Onde a fila para e espera o usuário. É a única parte editável da fila padrão.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueFlow {
    #[serde(default)]
    pub plan_approval: PlanApproval,
    #[serde(default)]
    pub publication: PublicationMode,
    /// Aprovação do resultado de cada agente da fila, pelo id dele (único na fila). Agente sem entrada: `Never`.
    #[serde(default)]
    pub step_policies: BTreeMap<String, ResultApproval>,
}

impl QueueFlow {
    /// Aprovação do resultado do agente nesta fila. O Planejador e o Publicador não têm (as paradas deles são o plano e a
    /// publicação), mesmo que uma entrada antiga ou escrita à mão diga outra coisa.
    pub fn result_approval_of(&self, agent_id: &str, role: AgentRole) -> ResultApproval {
        if !role.has_result_approval() {
            return ResultApproval::Never;
        }
        self.step_policies.get(agent_id).copied().unwrap_or_default()
    }
}

/// Cada aprovação de resultado é de um agente da fila que aceita essa parada (`agents` = os agentes da fila, na ordem).
pub fn validate_step_policies(policies: &BTreeMap<String, ResultApproval>, agents: &[AgentProfile]) -> Result<(), String> {
    for agent_id in policies.keys() {
        let Some(agent) = agents.iter().find(|agent| agent.id == *agent_id) else {
            return Err(match locale() {
                Locale::PtBr => format!("A aprovação do resultado cita um agente que não está na fila ({agent_id})."),
                Locale::En => format!("The result approval names an agent that is not in the queue ({agent_id})."),
            });
        };
        if !agent.role.has_result_approval() {
            return Err(match locale() {
                Locale::PtBr => format!(
                    "{} não tem aprovação do resultado: a parada dele é a {}.",
                    agent.name,
                    if agent.role == AgentRole::Planner { "aprovação do plano" } else { "publicação" }
                ),
                Locale::En => format!(
                    "{} has no result approval: its stop is {}.",
                    agent.name,
                    if agent.role == AgentRole::Planner { "the plan approval" } else { "publishing" }
                ),
            });
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestrationQueue {
    pub id: String,
    pub name: String,
    /// Agentes na ordem em que atuam.
    pub agent_ids: Vec<String>,
    /// A fila padrão é travada: não pode ser alterada nem excluída.
    #[serde(default)]
    pub is_built_in: bool,
    /// Aprovação do plano e publicação (filas gravadas antes ficam com os padrões).
    #[serde(flatten)]
    pub flow: QueueFlow,
}

/// Quem recebe os bloqueios do Desenvolvedor (`agents` = os agentes da fila, na ordem): o agente logo antes dele. Sem
/// Desenvolvedor ou sem ninguém antes dele, um bloqueio para a execução.
pub fn blocker_resolver(agents: &[AgentProfile]) -> Option<&AgentProfile> {
    let developer = agents.iter().position(|a| a.role == AgentRole::Developer)?;
    developer.checked_sub(1).map(|before| &agents[before])
}

/// Dados que o usuário define numa fila personalizada.
#[derive(Debug, Clone)]
pub struct QueueDraft {
    pub name: String,
    pub agent_ids: Vec<String>,
    pub flow: QueueFlow,
}

impl QueueDraft {
    /// Valida o nome (a composição é conferida em `validate_agent_ids` e `validate_sequence`).
    pub fn normalized(self) -> Result<QueueDraft, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err(tr("Informe o nome da fila.", "Enter the queue name.").into());
        }
        if name.chars().count() > MAX_NAME_LENGTH {
            return Err(match locale() {
                Locale::PtBr => format!("O nome da fila pode ter no máximo {MAX_NAME_LENGTH} caracteres."),
                Locale::En => format!("The queue name can have at most {MAX_NAME_LENGTH} characters."),
            });
        }
        Ok(QueueDraft { name, agent_ids: self.agent_ids, flow: self.flow })
    }
}

/// Fila não vazia e sem agente repetido.
pub fn validate_agent_ids(agent_ids: &[String]) -> Result<(), String> {
    if agent_ids.is_empty() {
        return Err(tr("Adicione ao menos um agente à fila.", "Add at least one agent to the queue.").into());
    }
    let has_duplicate = agent_ids.iter().enumerate().any(|(i, id)| agent_ids[..i].contains(id));
    if has_duplicate {
        return Err(tr("Um agente aparece mais de uma vez na fila.", "An agent appears more than once in the queue.").into());
    }
    Ok(())
}

/// A ordem precisa fazer sentido: os agentes obrigatórios presentes seguem as etapas
/// (Planejador → Desenvolvedor → Testador/Revisor); os personalizados entram em qualquer posição.
pub fn validate_sequence(agents: &[AgentProfile]) -> Result<(), String> {
    let mut latest: Option<(&AgentProfile, u8)> = None;
    for agent in agents {
        if !agent.is_orchestrated {
            return Err(match locale() {
                Locale::PtBr => format!("{} não participa de filas de orquestração.", agent.name),
                Locale::En => format!("{} does not take part in orchestration queues.", agent.name),
            });
        }
        let Some(stage) = agent.role.stage() else { continue };
        match latest {
            Some((previous, previous_stage)) if stage < previous_stage => {
                return Err(match locale() {
                    Locale::PtBr => format!("{} precisa vir antes de {}.", agent.name, previous.name),
                    Locale::En => format!("{} must come before {}.", agent.name, previous.name),
                });
            }
            Some((_, previous_stage)) if stage == previous_stage => {}
            _ => latest = Some((agent, stage)),
        }
    }
    Ok(())
}

/// Converte a ordem única gravada por versões anteriores numa fila personalizada, se ela tinha agentes personalizados.
/// Os personalizados mantêm a posição; as vagas dos obrigatórios são preenchidas na ordem das etapas.
pub fn migrate_legacy_order(order: &[String], agents: &[AgentProfile]) -> Option<Vec<String>> {
    let queued: Vec<&AgentProfile> =
        order.iter().filter_map(|id| agents.iter().find(|a| &a.id == id && a.is_orchestrated)).collect();
    if !queued.iter().any(|a| !a.is_built_in) {
        return None;
    }
    let mut built_ins: Vec<&AgentProfile> = queued.iter().copied().filter(|a| a.is_built_in).collect();
    built_ins.sort_by_key(|a| a.role.stage());
    let mut next_built_in = built_ins.into_iter();
    let ids = queued
        .iter()
        .map(|a| if a.is_built_in { next_built_in.next().expect("mesma quantidade de vagas") } else { a })
        .map(|a| a.id.clone())
        .collect();
    Some(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::outbound::seed::default_agents;
    use crate::domain::agent::{AgentAppearance, AgentRole};

    fn custom(id: &str) -> AgentProfile {
        let mut agent = default_agents().remove(1);
        agent.id = id.into();
        agent.name = id.into();
        agent.role = AgentRole::Custom;
        agent.is_built_in = false;
        agent.appearance = AgentAppearance { glyph: "book".into(), color: "#000000".into() };
        agent
    }

    fn agents_by_id(ids: &[&str]) -> Vec<AgentProfile> {
        let mut all = default_agents();
        all.push(custom("doc"));
        ids.iter().map(|id| all.iter().find(|a| a.id == *id).unwrap().clone()).collect()
    }

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn sequence_follows_stages_and_custom_agents_go_anywhere() {
        assert!(validate_sequence(&agents_by_id(&["planner", "developer", "tester", "reviewer"])).is_ok());
        assert!(validate_sequence(&agents_by_id(&["doc", "planner", "developer"])).is_ok());
        assert!(validate_sequence(&agents_by_id(&["developer", "reviewer", "tester"])).is_ok(), "Testador e Revisor em qualquer ordem");
        assert!(validate_sequence(&agents_by_id(&["planner", "doc", "reviewer"])).is_ok(), "obrigatórios podem ficar de fora");

        let error = validate_sequence(&agents_by_id(&["planner", "tester", "developer"])).unwrap_err();
        assert_eq!(error, "Desenvolvedor precisa vir antes de Testador.");
        let english = crate::domain::locale::with_locale(Locale::En, || {
            let agents = agents_by_id(&["planner", "tester", "developer"]);
            (validate_sequence(&agents).unwrap_err(), validate_agent_ids(&[]).unwrap_err(), migrated_queue_name())
        });
        assert!(english.0.contains(" must come before "), "{}", english.0);
        assert_eq!(english.1, "Add at least one agent to the queue.");
        assert_eq!(english.2, "My queue");
        assert!(validate_sequence(&agents_by_id(&["reviewer", "doc", "planner"])).is_err());
        assert!(validate_sequence(&agents_by_id(&["assistant", "developer"])).is_err(), "o Assistente não entra em filas");
    }

    #[test]
    fn draft_requires_name_agents_and_no_repetition() {
        let draft = |name: &str| QueueDraft {
            name: name.into(),
            agent_ids: ids(&["developer"]),
            flow: QueueFlow::default(),
        }
        .normalized();
        assert_eq!(draft("  Rápida ").unwrap().name, "Rápida");
        assert!(draft(" ").is_err());
        assert!(draft(&"a".repeat(MAX_NAME_LENGTH + 1)).is_err());
        assert!(validate_agent_ids(&ids(&["developer"])).is_ok());
        assert!(validate_agent_ids(&[]).is_err());
        assert!(validate_agent_ids(&ids(&["developer", "developer"])).is_err());
    }

    #[test]
    fn the_agent_right_before_the_developer_resolves_the_blockers() {
        let resolver = |ids: &[&str]| blocker_resolver(&agents_by_id(ids)).map(|a| a.id.clone());
        assert_eq!(resolver(&["planner", "developer", "tester"]).as_deref(), Some("planner"));
        assert_eq!(resolver(&["planner", "doc", "developer", "tester"]).as_deref(), Some("doc"));
        assert_eq!(resolver(&["developer", "tester"]), None, "ninguém antes do Desenvolvedor");
        assert_eq!(resolver(&["planner", "tester"]), None, "sem Desenvolvedor ninguém bloqueia");
    }

    #[test]
    fn legacy_order_becomes_a_queue_only_with_custom_agents() {
        let mut agents = default_agents();
        agents.push(custom("doc"));
        assert_eq!(migrate_legacy_order(&ids(&["reviewer", "planner", "developer"]), &agents), None);

        // Obrigatórios fora de ordem são reacomodados nas mesmas vagas; o personalizado fica onde estava.
        let migrated = migrate_legacy_order(&ids(&["reviewer", "assistant", "doc", "planner", "sumiu"]), &agents).unwrap();
        assert_eq!(migrated, ids(&["planner", "doc", "reviewer"]));
        assert!(validate_sequence(&migrated.iter().map(|id| agents.iter().find(|a| &a.id == id).unwrap().clone()).collect::<Vec<_>>()).is_ok());
    }

    #[test]
    fn plan_approval_waits_only_when_the_choice_says_so() {
        assert!(PlanApproval::Never.approves_by_itself(PlanSignal::Doubts), "nunca pede, nem com dúvidas");
        assert!(PlanApproval::WhenInDoubt.approves_by_itself(PlanSignal::Ready));
        assert!(!PlanApproval::WhenInDoubt.approves_by_itself(PlanSignal::Doubts));
        assert!(!PlanApproval::Always.approves_by_itself(PlanSignal::Ready));
    }

    #[test]
    fn publication_mode_decides_the_start_and_the_approval_of_each_write() {
        assert!(PublicationMode::Automatic.starts_by_itself());
        assert!(!PublicationMode::OnClick.starts_by_itself());
        assert!(PublicationMode::ApproveEachStep.starts_by_itself());
        assert_eq!(PublicationMode::ApproveEachStep.publishing_approval(), PublishingApproval::Always);
        assert_eq!(PublicationMode::Automatic.publishing_approval(), PublishingApproval::ByPermissionMode);
        assert_eq!(PublicationMode::OnClick.publishing_approval(), PublishingApproval::ByPermissionMode);
    }

    #[test]
    fn flow_keys_are_stable_and_old_queues_get_the_defaults() {
        let flow = QueueFlow {
            plan_approval: PlanApproval::WhenInDoubt,
            publication: PublicationMode::ApproveEachStep,
            step_policies: BTreeMap::from([("tester".to_string(), ResultApproval::WhenInDoubt)]),
        };
        let json = serde_json::to_value(&flow).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "planApproval": "whenInDoubt", "publication": "approveEachStep", "stepPolicies": { "tester": "whenInDoubt" } })
        );
        assert_eq!(serde_json::to_value(ResultApproval::Never).unwrap(), "never");
        assert_eq!(serde_json::to_value(ResultApproval::Always).unwrap(), "always");
        assert_eq!(serde_json::to_value(PlanApproval::Never).unwrap(), "never");
        assert_eq!(serde_json::to_value(PublicationMode::Automatic).unwrap(), "automatic");
        assert_eq!(serde_json::to_value(PublicationMode::OnClick).unwrap(), "onClick");
        assert_eq!(serde_json::to_value(PlanApproval::Always).unwrap(), "always");

        let old_json = serde_json::json!({ "id": "q", "name": "Q", "agentIds": ["developer"] });
        let old: OrchestrationQueue = serde_json::from_value(old_json).unwrap();
        assert_eq!(
            old.flow,
            QueueFlow { plan_approval: PlanApproval::Always, publication: PublicationMode::OnClick, step_policies: BTreeMap::new() }
        );
        let saved = serde_json::to_value(OrchestrationQueue { flow, ..old }).unwrap();
        assert_eq!((saved["planApproval"].as_str(), saved["publication"].as_str()), (Some("whenInDoubt"), Some("approveEachStep")));
        assert_eq!(saved["stepPolicies"]["tester"], "whenInDoubt", "as aprovações de resultado ficam no nível da fila");
    }

    #[test]
    fn result_approval_waits_only_when_the_choice_says_so() {
        assert!(ResultApproval::Never.approves_by_itself(ResultSignal::Doubts));
        assert!(ResultApproval::WhenInDoubt.approves_by_itself(ResultSignal::Ready));
        assert!(!ResultApproval::WhenInDoubt.approves_by_itself(ResultSignal::Doubts));
        assert!(!ResultApproval::Always.approves_by_itself(ResultSignal::Ready));
        assert_eq!(ResultApproval::default(), ResultApproval::Never, "filas gravadas antes andam como andavam");
    }

    #[test]
    fn only_the_agents_of_the_queue_with_a_result_stop_take_a_result_approval() {
        let agents = agents_by_id(&["planner", "doc", "developer", "tester", "publisher"]);
        let policies = |entries: &[(&str, ResultApproval)]| entries.iter().map(|(id, a)| (id.to_string(), *a)).collect();
        assert!(validate_step_policies(&policies(&[("doc", ResultApproval::Always), ("tester", ResultApproval::WhenInDoubt)]), &agents).is_ok());
        assert_eq!(
            validate_step_policies(&policies(&[("planner", ResultApproval::Always)]), &agents).unwrap_err(),
            "Planejador não tem aprovação do resultado: a parada dele é a aprovação do plano."
        );
        assert!(validate_step_policies(&policies(&[("publisher", ResultApproval::Always)]), &agents).is_err());
        assert!(validate_step_policies(&policies(&[("reviewer", ResultApproval::Always)]), &agents).is_err(), "fora da fila");

        let flow = QueueFlow { step_policies: policies(&[("doc", ResultApproval::Always), ("planner", ResultApproval::Always)]), ..QueueFlow::default() };
        assert_eq!(flow.result_approval_of("doc", AgentRole::Custom), ResultApproval::Always);
        assert_eq!(flow.result_approval_of("tester", AgentRole::Tester), ResultApproval::Never, "sem entrada, segue direto");
        assert_eq!(flow.result_approval_of("planner", AgentRole::Planner), ResultApproval::Never, "o plano tem a parada dele");
    }

    #[test]
    fn the_publisher_comes_last() {
        let agents = default_agents();
        let by_id = |id: &str| agents.iter().find(|a| a.id == id).unwrap().clone();
        assert!(validate_sequence(&[by_id("planner"), by_id("developer"), by_id("reviewer"), by_id("publisher")]).is_ok());
        let early = validate_sequence(&[by_id("planner"), by_id("publisher"), by_id("developer")]).unwrap_err();
        assert_eq!(early, "Desenvolvedor precisa vir antes de Publicador.");
    }
}
