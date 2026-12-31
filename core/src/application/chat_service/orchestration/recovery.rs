//! "Quando der errado" (`RecoveryMode`): o Orquestrador lê por que um agente reprovou ou bloqueou e decide quem refaz. Com
//! "Perguntar antes", depois de algumas voltas seguidas sem o usuário, sem resposta dele ou quando ele pede o usuário, a
//! fila espera o usuário com a sugestão (`RunStatus::AwaitingRecovery`). Ele nunca pula as paradas da fila: quem refaz anda
//! pelas mesmas aprovações de sempre. Uma falha técnica fica fora: a execução para e oferece continuar.
use super::*;
use crate::application::recovery_advisor::{decide_recovery, RecoveryInput};
use crate::domain::conversation::Role;
use crate::domain::queue::RecoveryMode;
use crate::domain::recovery::{
    no_recovery_awaiting, recovery_choice_unavailable, unattended_reason, PendingRecovery, RecoveryChoice, RecoveryDecision, RecoverySuggestion,
    Trouble,
};

impl ChatService {
    /// Uma reprovação ou um bloqueio. "Orquestrador decide": a decisão vale enquanto as voltas seguidas sem o usuário não se
    /// esgotam (`Run::needs_the_user_to_return`). Senão (perguntar antes, voltas esgotadas, sem resposta do Orquestrador ou
    /// ele pedindo o usuário) a fila espera o usuário.
    pub(super) async fn recover(
        &self,
        conversation_id: &str,
        run: &mut Run,
        trouble: Trouble,
        agent: &AgentProfile,
        step: StepKind,
        message_id: &str,
        cancel: &CancelSignal,
    ) {
        let candidates = self.recovery_candidates(run, trouble, agent);
        let needs_user = run.needs_the_user_to_return();
        let decision = match candidates.is_empty() {
            true => Err(tr("Não há a quem mandar o trabalho nesta execução.", "There is no one to send the work to in this run.").to_string()),
            false => self.ask_orchestrator(conversation_id, run, trouble, agent, message_id, &candidates, cancel).await,
        };
        if cancel.is_cancelled() {
            run.cancel();
            return;
        }
        let decides_alone = run.flow.recovery == RecoveryMode::Orchestrator;
        match decision {
            Ok(RecoveryDecision::SendTo { agent_id, reason }) if decides_alone && !needs_user => {
                self.send_recovery_to(run, trouble, &agent_id);
                let target = self.agent_name(&agent_id);
                let note = decided_note(trouble, &agent.name, &target, &reason, round_of(run, trouble));
                self.post_note(conversation_id, Message::agent_note(&agent.id, &run.id, step, note, None));
            }
            decision => {
                let (suggestion, reason) = match decision {
                    Ok(RecoveryDecision::SendTo { agent_id, reason }) => (Some(RecoverySuggestion { agent_id, reason: reason.clone() }), reason),
                    Ok(RecoveryDecision::AskUser { reason }) => (None, reason),
                    Err(error) => (None, error),
                };
                // Voltas esgotadas: o motivo da parada são elas; a sugestão (se houver) diz o que ele recomendaria.
                let reason = if needs_user && decides_alone { unattended_reason(run.unattended_returns) } else { reason };
                run.wait_for_recovery(PendingRecovery {
                    trouble,
                    agent_id: agent.id.clone(),
                    message_id: message_id.to_string(),
                    suggestion,
                    reason,
                    candidate_ids: candidates.iter().map(|candidate| candidate.id.clone()).collect(),
                    fallback_agent_id: self.fallback_agent_id(run, trouble, &candidates),
                });
            }
        }
    }

    /// O usuário decidiu no cartão: manda a um agente (o sugerido ou outro que pode refazer) ou encerra (a execução fica
    /// reprovada ou bloqueada, e uma mensagem continua dali).
    pub async fn resolve_recovery(&self, conversation_id: &str, choice: RecoveryChoice) -> Result<Run, AppError> {
        let reservation = self.reserve_stream(conversation_id)?;
        let conversation = self.repository.get(conversation_id).map_err(AppError::Internal)?.ok_or_else(|| conversation_not_found(conversation_id))?;
        let mut run = conversation.run.clone().filter(|run| run.status == RunStatus::AwaitingRecovery)
            .ok_or_else(|| AppError::RuleViolated(no_recovery_awaiting().into()))?;
        let RecoveryChoice::SendTo { agent_id } = choice else {
            run.end_recovery().map_err(AppError::RuleViolated)?;
            self.close_work_copies(&mut run).await;
            let is_saved = self.persist_run(conversation_id, &run)?;
            drop(reservation);
            if is_saved {
                self.publish_run(conversation_id, &run);
            }
            return Ok(run);
        };
        let pending = run.pending_recovery.as_ref().ok_or_else(|| AppError::RuleViolated(no_recovery_awaiting().into()))?;
        if !pending.accepts(&agent_id) {
            return Err(AppError::RuleViolated(recovery_choice_unavailable().into()));
        }
        self.apply_recovery_target(&conversation, &mut run, &agent_id)?;
        self.save_run(conversation_id, &run)?;
        self.spawn_run(reservation, run.clone());
        Ok(run)
    }

    /// Mensagem do usuário com um problema esperando: ela orienta quem refaz, que é o sugerido pelo Orquestrador (ou, sem
    /// sugestão, o de sempre).
    pub(super) fn recovery_target_of_message(&self, run: &Run) -> Result<String, AppError> {
        let pending = run.pending_recovery.as_ref().ok_or_else(|| AppError::RuleViolated(no_recovery_awaiting().into()))?;
        pending.message_target().map(str::to_string).ok_or_else(|| {
            AppError::RuleViolated(
                tr(
                    "Ninguém para refazer este trabalho: encerre no cartão e chame com @ quem continua.",
                    "No one to redo this work: end it on the card and call with @ who continues.",
                )
                .into(),
            )
        })
    }

    /// Tira o problema da espera e manda o trabalho a `target` (a mensagem do usuário, se houver, já está na conversa).
    pub(super) fn apply_recovery_target(&self, conversation: &Conversation, run: &mut Run, target: &str) -> Result<(), AppError> {
        let pending = run.take_pending_recovery().map_err(AppError::RuleViolated)?;
        // Cartões de bloqueio salvos por versões que retomavam o desenvolvimento dentro da entrega.
        if pending.trouble == Trouble::Blocked && run.return_point.is_none() {
            if let Some(task) = self.revision_task(conversation, run, run.next_index)? {
                *run = task;
            }
        }
        // Quem refaz pode ter saído da fila (ou perdido o LLM) enquanto o problema esperava.
        self.ready_agents(&[target.to_string()])?;
        if pending.trouble == Trouble::Rejected && !run.agent_ids.iter().any(|id| id == target) {
            return Err(AppError::RuleViolated(agent_not_in_run().into()));
        }
        self.send_recovery_to(run, pending.trouble, target);
        Ok(())
    }

    /// Manda o trabalho: numa reprovação, a vez volta a `target` e a fila segue dele; num bloqueio, `target` resolve e o
    /// Desenvolvedor retoma.
    fn send_recovery_to(&self, run: &mut Run, trouble: Trouble, target: &str) {
        match trouble {
            Trouble::Rejected => {
                if let Some(index) = run.agent_ids.iter().position(|id| id == target) {
                    run.send_back_to(index);
                }
            }
            Trouble::Blocked => run.send_blocker_to(target),
        }
    }

    /// Quem pode receber o trabalho: numa reprovação, quem veio antes de quem reprovou; num bloqueio, qualquer agente da
    /// execução menos o Desenvolvedor. Nunca o Publicador nem quem vem depois dele (só atuam ao publicar).
    fn recovery_candidates(&self, run: &Run, trouble: Trouble, agent: &AgentProfile) -> Vec<AgentProfile> {
        let agents: Vec<AgentProfile> = run.agent_ids.iter().filter_map(|id| self.agents.find(id)).collect();
        let before_publication = agents.iter().position(|a| a.role.acts_only_on_publish()).unwrap_or(agents.len());
        let reach = match trouble {
            Trouble::Rejected => {
                let position = agents.iter().position(|a| a.id == agent.id).unwrap_or(run.next_index);
                position.min(before_publication)
            }
            Trouble::Blocked => before_publication,
        };
        agents.into_iter().take(reach).filter(|a| a.id != agent.id).collect()
    }

    /// Quem recebe a mensagem do usuário sem uma sugestão: o Desenvolvedor numa reprovação, quem costuma resolver num bloqueio
    /// ou, sem ele entre os que podem, o mais próximo de quem reprovou.
    fn fallback_agent_id(&self, run: &Run, trouble: Trouble, candidates: &[AgentProfile]) -> Option<String> {
        let usual = match trouble {
            Trouble::Rejected => self.developer_index(run).and_then(|index| run.agent_ids.get(index)),
            Trouble::Blocked => run.blocker_resolver_id.as_ref(),
        };
        candidates.iter().find(|agent| Some(&agent.id) == usual).or(candidates.last()).map(|agent| agent.id.clone())
    }

    #[allow(clippy::too_many_arguments)]
    async fn ask_orchestrator(
        &self,
        conversation_id: &str,
        run: &Run,
        trouble: Trouble,
        agent: &AgentProfile,
        message_id: &str,
        candidates: &[AgentProfile],
        cancel: &CancelSignal,
    ) -> Result<RecoveryDecision, String> {
        let orchestrator = run.orchestrator.clone().unwrap_or_default();
        let (provider, model, effort) =
            self.router_model(orchestrator.model.as_ref(), orchestrator.effort.as_ref()).map_err(|error| error.to_string())?;
        let conversation = self.repository.get(conversation_id).ok().flatten().ok_or_else(|| conversation_not_found(conversation_id).to_string())?;
        let report = conversation.messages.iter().find(|message| message.id == message_id).map(|message| message.content.clone()).unwrap_or_default();
        let request = conversation.messages.iter().rev().find(|message| message.role == Role::User).map(|message| message.content.clone());
        let history: Vec<Message> =
            conversation.messages.iter().filter(|message| message.run_id.as_deref() == Some(run.id.as_str())).cloned().collect();
        let agent_name = |id: &str| self.agents.find(id).map(|agent| agent.name);
        let input = RecoveryInput {
            trouble,
            agent,
            report: &report,
            candidates,
            rejection_rounds: run.developer_returns,
            blocker_rounds: run.blocker_returns,
            request: request.as_deref().unwrap_or_default(),
            history: &history,
            agent_name: &agent_name,
        };
        decide_recovery(provider.as_ref(), model, effort, &input, cancel).await
    }

    fn agent_name(&self, agent_id: &str) -> String {
        self.agents.find(agent_id).map(|agent| agent.name).unwrap_or_else(|| removed_agent_name())
    }
}

/// Em que volta a execução está, no tipo de problema.
fn round_of(run: &Run, trouble: Trouble) -> u8 {
    match trouble {
        Trouble::Rejected => run.developer_returns,
        Trouble::Blocked => run.blocker_returns,
    }
}

/// A decisão do Orquestrador na conversa: o que deu errado, para quem foi, o motivo e a volta.
fn decided_note(trouble: Trouble, agent: &str, target: &str, reason: &str, round: u8) -> String {
    match (trouble, locale()) {
        (Trouble::Rejected, Locale::PtBr) => format!("Orquestrador: {agent} reprovou → {target}. Motivo: {reason} (volta {round})"),
        (Trouble::Rejected, Locale::En) => format!("Orchestrator: {agent} rejected → {target}. Reason: {reason} (round {round})"),
        (Trouble::Blocked, Locale::PtBr) => {
            format!("Orquestrador: o bloqueio de {agent} vai a {target}. Motivo: {reason} (bloqueio {round})")
        }
        (Trouble::Blocked, Locale::En) => format!("Orchestrator: {agent}'s blocker goes to {target}. Reason: {reason} (blocker {round})"),
    }
}
