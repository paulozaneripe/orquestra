//! Caso de uso do painel Acompanhar execuções: as conversas de fila pela execução mais recente, filtradas pela situação.
use std::sync::Arc;

use crate::application::error::AppError;
use crate::application::ports::ConversationRepository;
use crate::domain::orchestration::RunActivity;
use crate::domain::run_overview::{RunActivityCounts, RunOverviewCursor, RunOverviewPage};

/// Conversas por página do painel.
pub const DEFAULT_PAGE_SIZE: usize = 30;

pub struct RunOverviewService {
    conversations: Arc<dyn ConversationRepository>,
}

impl RunOverviewService {
    pub fn new(conversations: Arc<dyn ConversationRepository>) -> Self {
        Self { conversations }
    }

    /// Página do painel: as conversas na situação pedida (sem filtro, todas), da execução atualizada mais recentemente para
    /// a mais antiga, a partir do cursor (exclusivo). Os contadores contam todas as conversas, qualquer que seja o filtro.
    pub fn page(&self, activity: Option<RunActivity>, limit: Option<usize>, after: Option<&RunOverviewCursor>) -> Result<RunOverviewPage, AppError> {
        let limit = limit.unwrap_or(DEFAULT_PAGE_SIZE).max(1);
        let all = self.conversations.latest_runs().map_err(AppError::Internal)?;
        let mut counts = RunActivityCounts::default();
        all.iter().for_each(|overview| counts.add(overview.activity));
        let mut matching = all
            .into_iter()
            .filter(|overview| activity.is_none_or(|wanted| overview.activity == wanted))
            .filter(|overview| after.is_none_or(|cursor| cursor.precedes(overview)));
        let mut items: Vec<_> = matching.by_ref().take(limit).collect();
        let next_cursor = matching.next().and(items.last().map(RunOverviewCursor::of));
        let ids: Vec<String> = items.iter().map(|overview| overview.conversation_id.clone()).collect();
        let mut steps = self.conversations.run_steps(&ids).map_err(AppError::Internal)?;
        for overview in &mut items {
            overview.steps = steps.remove(&overview.conversation_id).unwrap_or_default();
        }
        Ok(RunOverviewPage { items, counts, next_cursor })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone, Utc};

    use super::*;
    use crate::adapters::outbound::storage::sqlite_conversations::SqliteConversationRepository;
    use crate::domain::conversation::{Conversation, Message, MessageStatus};
    use crate::domain::orchestration::{Run, RunKind, RunStatus, StepKind, Verdict};

    /// Resposta de um agente na execução, com o veredito e os tokens dela.
    fn agent_reply(run: &Run, agent_id: &str, step: StepKind, verdict: Option<Verdict>, tokens: u64) -> Message {
        let mut reply = Message::assistant_placeholder("demo", "demo-echo");
        reply.status = MessageStatus::Complete;
        reply.agent_id = Some(agent_id.into());
        reply.run_id = Some(run.id.clone());
        reply.step = Some(step);
        reply.verdict = verdict;
        reply.context_tokens = Some(tokens);
        reply
    }

    /// Execução com a situação e as datas indicadas (minutos a partir de uma hora fixa).
    fn run_at(status: RunStatus, started_minute: i64, minutes: i64) -> Run {
        let mut run = Run::new(vec!["planner".into(), "developer".into(), "tester".into()]);
        run.status = status;
        run.created_at = Utc.with_ymd_and_hms(2026, 12, 13, 9, 0, 0).unwrap() + Duration::minutes(started_minute);
        run.updated_at = run.created_at + Duration::minutes(minutes);
        run
    }

    /// Grava uma conversa de fila com as execuções em ordem (a última é a mais recente) e uma resposta de 100 tokens em cada.
    fn save_queue_conversation(repository: &SqliteConversationRepository, title: &str, runs: Vec<Run>) -> String {
        let mut conversation = Conversation::new("assistant", Some("queue-default".into()), "demo", "demo-echo");
        conversation.push_message(Message::user(title.into()));
        conversation.rename(title).unwrap();
        for run in runs {
            conversation.push_message(agent_reply(&run, "planner", StepKind::Plan, None, 100));
            conversation.run = Some(run);
            repository.save(&conversation).unwrap();
        }
        conversation.id
    }

    #[test]
    fn one_line_per_conversation_with_the_latest_run_and_the_totals_of_all() {
        let repository = Arc::new(SqliteConversationRepository::open_in_memory());
        let first = run_at(RunStatus::Approved, 0, 10);
        let mut publication = run_at(RunStatus::Running, 20, 5);
        publication.kind = RunKind::Delivery;
        let id = save_queue_conversation(&repository, "Tarefa publicada", vec![first, publication.clone()]);
        let mut free_chat = Conversation::new("assistant", None, "demo", "demo-echo");
        free_chat.push_message(Message::user("sem fila".into()));
        repository.save(&free_chat).unwrap();

        let page = RunOverviewService::new(repository).page(None, None, None).unwrap();
        assert_eq!(page.items.len(), 1, "o chat livre não tem execução");
        let line = &page.items[0];
        assert_eq!((line.conversation_id.as_str(), line.title.as_str()), (id.as_str(), "Tarefa publicada"));
        assert_eq!(line.run.id, publication.id);
        assert_eq!(line.activity, RunActivity::Running);
        assert_eq!(line.tokens, 200);
        assert_eq!(line.elapsed_ms, 15 * 60 * 1000);
        assert_eq!(line.steps.len(), 2);
        assert_eq!(line.steps[1].run_id, publication.id);
    }

    #[test]
    fn filters_by_activity_counting_all_and_pages_from_the_cursor() {
        let repository = Arc::new(SqliteConversationRepository::open_in_memory());
        let running = save_queue_conversation(&repository, "Andando", vec![run_at(RunStatus::Running, 50, 1)]);
        let waiting = save_queue_conversation(&repository, "Plano", vec![run_at(RunStatus::AwaitingPlanApproval, 40, 1)]);
        let failed = save_queue_conversation(&repository, "Falhou", vec![run_at(RunStatus::Failed, 30, 1)]);
        let rejected = save_queue_conversation(&repository, "Reprovada", vec![run_at(RunStatus::Rejected, 20, 1)]);
        let service = RunOverviewService::new(repository);

        let all = service.page(None, Some(2), None).unwrap();
        assert_eq!(all.counts, RunActivityCounts { running: 1, waiting_for_user: 1, done: 0, stopped: 2 });
        assert_eq!(all.items.iter().map(|i| i.conversation_id.clone()).collect::<Vec<_>>(), [running, waiting]);
        let rest = service.page(None, Some(2), all.next_cursor.as_ref()).unwrap();
        assert_eq!(rest.items.iter().map(|i| i.conversation_id.clone()).collect::<Vec<_>>(), [failed.clone(), rejected.clone()]);
        assert!(rest.next_cursor.is_none());

        let stopped = service.page(Some(RunActivity::Stopped), Some(1), None).unwrap();
        assert_eq!(stopped.items[0].conversation_id, failed);
        assert_eq!(stopped.counts, all.counts, "os contadores não dependem do filtro");
        let next = service.page(Some(RunActivity::Stopped), Some(1), stopped.next_cursor.as_ref()).unwrap();
        assert_eq!(next.items[0].conversation_id, rejected);
        assert!(next.next_cursor.is_none());
    }
}
