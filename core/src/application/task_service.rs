//! Caso de uso da aba Tarefa: acha a chave da tarefa nas branches da execução, no plano ou no pedido e traz a tarefa do
//! YouTrack. As escritas são só pelos botões da aba: o `/dev-ia-review` e apagar um comentário do próprio usuário.
use std::sync::Arc;

use serde::Serialize;

use crate::application::error::AppError;
use crate::application::ports::{ConversationRepository, IssueTracker};
use crate::application::tool_hub::IntegrationCredentials;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::conversation::{Conversation, Role};
use crate::domain::issue::{find_issue_keys, IssueComment, IssueDetails, IssueUser, DEV_IA_REVIEW_COMMAND, MAX_ISSUE_LOOKUPS};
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

    /// Comenta na tarefa da conversa o texto que o usuário escreveu na aba e devolve a tarefa atualizada.
    pub async fn add_comment(&self, conversation_id: &str, text: &str) -> Result<ConversationTask, AppError> {
        let text = filled_comment(text)?;
        let task = self.find(conversation_id).await?;
        let issue = task.issue.as_ref().ok_or_else(without_task)?;
        let access = self.youtrack_access()?;
        self.tracker.add_comment(&access, &issue.key, text).await.map_err(AppError::RuleViolated)?;
        self.find(conversation_id).await
    }

    /// Troca o texto de um comentário do usuário e devolve a tarefa atualizada. Os marcadores escondidos do comentário
    /// (`IssueComment::hidden_markers`) voltam ao fim do texto novo.
    pub async fn edit_comment(&self, conversation_id: &str, comment_id: &str, text: &str) -> Result<ConversationTask, AppError> {
        let text = filled_comment(text)?;
        let task = self.find(conversation_id).await?;
        let issue = task.issue.as_ref().ok_or_else(without_task)?;
        let comment = own_comment(issue, comment_id)?;
        let text = if comment.hidden_markers.is_empty() { text.to_string() } else { format!("{text}\n{}", comment.hidden_markers) };
        let access = self.youtrack_access()?;
        self.tracker.update_comment(&access, &issue.key, comment_id, &text).await.map_err(AppError::RuleViolated)?;
        self.find(conversation_id).await
    }

    /// Apaga um comentário do usuário na tarefa da conversa e devolve a tarefa atualizada.
    pub async fn delete_comment(&self, conversation_id: &str, comment_id: &str) -> Result<ConversationTask, AppError> {
        let task = self.find(conversation_id).await?;
        let issue = task.issue.as_ref().ok_or_else(without_task)?;
        own_comment(issue, comment_id)?;
        let access = self.youtrack_access()?;
        self.tracker.delete_comment(&access, &issue.key, comment_id).await.map_err(AppError::RuleViolated)?;
        self.find(conversation_id).await
    }

    /// Usuários do YouTrack para mencionar com @ num comentário.
    pub async fn search_users(&self, query: &str) -> Result<Vec<IssueUser>, AppError> {
        let access = self.youtrack_access()?;
        self.tracker.search_users(&access, query.trim()).await.map_err(AppError::RuleViolated)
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

/// Um comentário que ainda está na tarefa e que é do usuário (`IssueComment::is_mine`): a mesma regra que mostra os
/// botões de editar e apagar.
fn own_comment<'a>(issue: &'a IssueDetails, comment_id: &str) -> Result<&'a IssueComment, AppError> {
    let comment = issue.comments.iter().find(|comment| !comment.id.is_empty() && comment.id == comment_id).ok_or_else(|| {
        AppError::RuleViolated(
            tr("O comentário não está mais na tarefa: atualize a aba.", "The comment is no longer on the task: refresh the tab.").into(),
        )
    })?;
    if !comment.is_mine {
        return Err(AppError::RuleViolated(
            tr("Só dá para editar e apagar os seus comentários.", "You can only edit and delete your own comments.").into(),
        ));
    }
    Ok(comment)
}

/// O texto de um comentário, sem os espaços das pontas; vazio não vai ao YouTrack.
fn filled_comment(text: &str) -> Result<&str, AppError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::RuleViolated(tr("Escreva o comentário antes de enviar.", "Write the comment before sending it.").into()));
    }
    Ok(text)
}

fn without_task() -> AppError {
    AppError::RuleViolated(tr("A conversa não tem uma tarefa do YouTrack.", "The conversation has no YouTrack task.").into())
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
    use crate::domain::orchestration::Run;
    use crate::domain::repository::{RunRepository, WorkCopyState};

    struct Connected;
    impl IntegrationCredentials for Connected {
        fn access(&self, _: IntegrationKind) -> Result<Option<IntegrationAccess>, String> {
            Ok(Some(IntegrationAccess { base_url: "https://youtrack".into(), token: "t".into() }))
        }
    }

    /// Só a CLOUD-2 existe; guarda as chaves consultadas e os comentários dela (o texto e se é do usuário do token).
    #[derive(Default)]
    struct FakeTracker(Mutex<Vec<String>>, Mutex<Vec<(String, bool)>>);

    #[async_trait]
    impl IssueTracker for FakeTracker {
        async fn issue(&self, _: &IntegrationAccess, key: &str) -> Result<Option<IssueDetails>, String> {
            self.0.lock().unwrap().push(key.into());
            let saved = self.1.lock().unwrap();
            let comments = saved.iter().enumerate().map(|(index, (text, is_mine))| IssueComment {
                id: format!("c{index}"),
                author: None,
                is_mine: *is_mine,
                text: text.clone(),
                created_at: None,
                hidden_markers: if *is_mine { "<!-- marcador -->".into() } else { String::new() },
            });
            let comments = comments.collect();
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
            self.1.lock().unwrap().push((text.into(), true));
            Ok(())
        }

        async fn update_comment(&self, _: &IntegrationAccess, key: &str, comment_id: &str, text: &str) -> Result<(), String> {
            assert_eq!(key, "CLOUD-2");
            let index: usize = comment_id.trim_start_matches('c').parse().unwrap();
            self.1.lock().unwrap()[index].0 = text.into();
            Ok(())
        }

        async fn search_users(&self, _: &IntegrationAccess, query: &str) -> Result<Vec<IssueUser>, String> {
            Ok(vec![IssueUser { login: query.into(), name: query.into() }])
        }

        async fn delete_comment(&self, _: &IntegrationAccess, key: &str, comment_id: &str) -> Result<(), String> {
            assert_eq!(key, "CLOUD-2");
            let index: usize = comment_id.trim_start_matches('c').parse().unwrap();
            self.1.lock().unwrap().remove(index);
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

        tracker.1.lock().unwrap().push(("* [caixa | CLOUD-2](https://gitlab/cloud/caixa/-/merge_requests/7)".into(), false));
        let task = service.request_review(&conversation.id).await.unwrap();
        assert_eq!(tracker.1.lock().unwrap().last().map(|(text, _)| text.as_str()), Some(DEV_IA_REVIEW_COMMAND));
        assert_eq!(task.issue.unwrap().comments.len(), 2, "devolve a tarefa já com o comentário");
    }

    #[tokio::test]
    async fn only_your_own_comment_still_on_the_task_is_deleted() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let tracker = Arc::new(FakeTracker::default());
        let service = TaskService::new(conversations.clone(), Arc::new(Connected), tracker.clone());
        let conversation = saved(&conversations, Some("feature/CLOUD-2"), "Resolva");
        tracker.1.lock().unwrap().extend([("De outra pessoa".to_string(), false), ("Meu".to_string(), true)]);

        let refused = service.delete_comment(&conversation.id, "c0").await;
        assert!(matches!(refused, Err(AppError::RuleViolated(_))), "o de outra pessoa não se apaga");
        assert!(matches!(service.delete_comment(&conversation.id, "c9").await, Err(AppError::RuleViolated(_))), "nem um que não está lá");
        assert_eq!(tracker.1.lock().unwrap().len(), 2);

        let task = service.delete_comment(&conversation.id, "c1").await.unwrap();
        let texts: Vec<String> = task.issue.unwrap().comments.into_iter().map(|comment| comment.text).collect();
        assert_eq!(texts, ["De outra pessoa"], "devolve a tarefa já sem o comentário");
    }


    #[tokio::test]
    async fn comments_are_added_and_only_your_own_are_edited_keeping_the_hidden_markers() {
        let conversations = Arc::new(SqliteConversationRepository::open_in_memory());
        let tracker = Arc::new(FakeTracker::default());
        let service = TaskService::new(conversations.clone(), Arc::new(Connected), tracker.clone());
        let conversation = saved(&conversations, Some("feature/CLOUD-2"), "Resolva");

        assert!(matches!(service.add_comment(&conversation.id, "  \n ").await, Err(AppError::RuleViolated(_))), "vazio não vai");
        let task = service.add_comment(&conversation.id, "  Feito, @ana.  ").await.unwrap();
        assert_eq!(task.issue.unwrap().comments[0].text, "Feito, @ana.", "sem os espaços das pontas");

        tracker.1.lock().unwrap().push(("De outra pessoa".into(), false));
        assert!(matches!(service.edit_comment(&conversation.id, "c1", "Mudei").await, Err(AppError::RuleViolated(_))), "o alheio não");
        service.edit_comment(&conversation.id, "c0", "Feito e revisado.").await.unwrap();
        assert_eq!(tracker.1.lock().unwrap()[0].0, "Feito e revisado.\n<!-- marcador -->", "o marcador escondido volta ao fim");
        assert_eq!(service.search_users(" ana ").await.unwrap()[0].login, "ana");
    }

}
