//! Caso de uso da aba Tarefa: acha a chave da tarefa nas branches da execução, no plano ou no pedido e traz a tarefa do
//! YouTrack. A única escrita é o `/dev-ia-review`, pelo botão da aba.
use std::sync::Arc;

use serde::Serialize;

use crate::application::error::AppError;
use crate::application::ports::{ConversationRepository, IssueTracker};
use crate::application::tool_hub::IntegrationCredentials;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::conversation::{Conversation, Role};
use crate::domain::issue::{find_issue_keys, IssueDetails, DEV_IA_REVIEW_COMMAND, MAX_ISSUE_LOOKUPS};
use crate::domain::orchestration::StepKind;
use crate::domain::setup::IntegrationKind;

/// A tarefa da conversa: as chaves achadas (na ordem de busca) e a primeira que existe no YouTrack.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationTask {
    pub keys: Vec<String>,
    pub issue: Option<IssueDetails>,
    /// Algum comentário cita um MR da tarefa: cabe pedir a revisão por IA (`IssueDetails::can_request_review`).
    pub can_request_review: bool,
}

pub struct TaskService {
    conversations: Arc<dyn ConversationRepository>,
    credentials: Arc<dyn IntegrationCredentials>,
    tracker: Arc<dyn IssueTracker>,
}

impl TaskService {
    pub fn new(conversations: Arc<dyn ConversationRepository>, credentials: Arc<dyn IntegrationCredentials>, tracker: Arc<dyn IssueTracker>) -> Self {
        Self { conversations, credentials, tracker }
    }

    pub async fn find(&self, conversation_id: &str) -> Result<ConversationTask, AppError> {
        let conversation = self
            .conversations
            .get(conversation_id)
            .map_err(AppError::Internal)?
            .ok_or_else(|| AppError::NotFound(format!("{} '{conversation_id}'", tr("conversa", "conversation"))))?;
        let keys = issue_keys_of(&conversation);
        if keys.is_empty() {
            return Ok(ConversationTask::default());
        }
        let access = self.youtrack_access()?;
        for key in keys.iter().take(MAX_ISSUE_LOOKUPS) {
            if let Some(issue) = self.tracker.issue(&access, key).await.map_err(AppError::RuleViolated)? {
                let can_request_review = issue.can_request_review();
                return Ok(ConversationTask { keys, issue: Some(issue), can_request_review });
            }
        }
        Ok(ConversationTask { keys, issue: None, can_request_review: false })
    }

    /// Comenta `/dev-ia-review` na tarefa da conversa (aciona a revisão dos MRs por IA na empresa) e devolve a tarefa
    /// atualizada. Só quando algum comentário cita um MR da tarefa: a mesma regra que mostra o botão.
    pub async fn request_review(&self, conversation_id: &str) -> Result<ConversationTask, AppError> {
        let task = self.find(conversation_id).await?;
        let without_task = || AppError::RuleViolated(tr("A conversa não tem uma tarefa do YouTrack.", "The conversation has no YouTrack task.").into());
        let issue = task.issue.as_ref().ok_or_else(without_task)?;
        if !task.can_request_review {
            let key = &issue.key;
            return Err(AppError::RuleViolated(match locale() {
                Locale::PtBr => format!("Nenhum comentário da {key} cita um MR dela ainda: não há o que revisar."),
                Locale::En => format!("No comment on {key} cites one of its MRs yet: there is nothing to review."),
            }));
        }
        let access = self.youtrack_access()?;
        self.tracker.add_comment(&access, &issue.key, DEV_IA_REVIEW_COMMAND).await.map_err(AppError::RuleViolated)?;
        self.find(conversation_id).await
    }

    fn youtrack_access(&self) -> Result<crate::application::ports::IntegrationAccess, AppError> {
        self.credentials.access(IntegrationKind::Youtrack).map_err(AppError::Internal)?.ok_or_else(|| {
            AppError::RuleViolated(
                tr(
                    "O YouTrack não está conectado: conecte-o em Configurações > Integrações.",
                    "YouTrack is not connected: connect it in Settings > Integrations.",
                )
                .into(),
            )
        })
    }
}

/// Onde a chave costuma estar, do mais certo ao menos: as branches da execução, o plano e os pedidos do usuário.
fn issue_keys_of(conversation: &Conversation) -> Vec<String> {
    let branches = conversation.run.iter().flat_map(|run| &run.repositories).map(|repository| repository.branch.as_str());
    let plans = conversation.messages.iter().filter(|message| message.step == Some(StepKind::Plan)).map(|message| message.content.as_str());
    let requests = conversation.messages.iter().filter(|message| message.role == Role::User).map(|message| message.content.as_str());
    find_issue_keys(branches.chain(plans).chain(requests))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::adapters::outbound::storage::sqlite_conversations::SqliteConversationRepository;
    use crate::application::ports::IntegrationAccess;
    use crate::domain::conversation::Message;
    use crate::domain::issue::IssueComment;
    use crate::domain::orchestration::Run;
    use crate::domain::repository::{RunRepository, WorkCopyState};

    struct Connected;
    impl IntegrationCredentials for Connected {
        fn access(&self, _: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
            Ok(Some(IntegrationAccess { base_url: "https://youtrack".into(), token: "t".into() }))
        }
    }

    /// Só a CLOUD-2 existe; guarda as chaves consultadas e os comentários feitos nela.
    #[derive(Default)]
    struct FakeTracker(Mutex<Vec<String>>, Mutex<Vec<String>>);

    #[async_trait]
    impl IssueTracker for FakeTracker {
        async fn issue(&self, _: &IntegrationAccess, key: &str) -> Result<Option<IssueDetails>, String> {
            self.0.lock().unwrap().push(key.into());
            let comments = self.1.lock().unwrap().iter().map(|text| IssueComment { author: None, text: text.clone(), created_at: None }).collect();
            Ok((key == "CLOUD-2").then(|| IssueDetails {
                key: key.into(),
                summary: "Validar CPF".into(),
                description: None,
                url: format!("https://youtrack/issue/{key}"),
                reporter: None,
                created_at: None,
                updated_at: None,
                fields: Vec::new(),
                tags: Vec::new(),
                comments,
            }))
        }

        async fn add_comment(&self, _: &IntegrationAccess, key: &str, text: &str) -> Result<(), String> {
            assert_eq!(key, "CLOUD-2");
            self.1.lock().unwrap().push(text.into());
            Ok(())
        }
    }

    fn saved(conversations: &SqliteConversationRepository, branch: Option<&str>, request: &str) -> Conversation {
        let mut conversation = Conversation::new("planner", Some("default"), "demo", "demo-echo");
        conversation.push_message(Message::user(request.into()));
        if let Some(branch) = branch {
            let mut run = Run::new(vec!["developer".into()]);
            run.repositories = vec![RunRepository {
                project: "cloud/caixa".into(),
                code_host: crate::domain::setup::IntegrationKind::Gitlab,
                branch: branch.into(),
                base_branch: None,
                local_path: None,
                needs_clone: false,
                work_copy: None,
                copy_state: WorkCopyState::Removed,
            }];
            conversation.run = Some(run);
        }
        conversations.save(&conversation).unwrap();
        conversation
    }

    #[tokio::test]
    async fn the_branch_comes_first_and_missing_keys_are_skipped() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let tracker = Arc::new(FakeTracker::default());
        let service = TaskService::new(conversations.clone(), Arc::new(Connected), tracker.clone());

        let with_branch = saved(&conversations, Some("feature/CLOUD-9"), "Resolva a CLOUD-2");
        let task = service.find(&with_branch.id).await.unwrap();
        assert_eq!(task.keys, ["CLOUD-9", "CLOUD-2"]);
        assert_eq!(task.issue.map(|issue| issue.key).as_deref(), Some("CLOUD-2"), "a da branch não existe: vale a do pedido");
        assert_eq!(tracker.0.lock().unwrap().as_slice(), ["CLOUD-9", "CLOUD-2"]);

        let without_key = saved(&conversations, None, "Crie a validação de CPF");
        assert_eq!(service.find(&without_key.id).await.unwrap(), ConversationTask::default(), "sem chave, nem consulta o YouTrack");
        assert_eq!(tracker.0.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn review_is_requested_only_after_a_merge_request_of_the_issue_is_cited() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let tracker = Arc::new(FakeTracker::default());
        let service = TaskService::new(conversations.clone(), Arc::new(Connected), tracker.clone());
        let conversation = saved(&conversations, Some("feature/CLOUD-2"), "Resolva");

        assert!(!service.find(&conversation.id).await.unwrap().can_request_review);
        assert!(matches!(service.request_review(&conversation.id).await, Err(AppError::RuleViolated(_))), "sem MR, não comenta");
        assert!(tracker.1.lock().unwrap().is_empty());

        tracker.1.lock().unwrap().push("* [caixa | CLOUD-2](https://gitlab/cloud/caixa/-/merge_requests/7)".into());
        let task = service.request_review(&conversation.id).await.unwrap();
        assert_eq!(tracker.1.lock().unwrap().last().map(String::as_str), Some(DEV_IA_REVIEW_COMMAND));
        assert_eq!(task.issue.unwrap().comments.len(), 2, "devolve a tarefa já com o comentário");
    }
}
