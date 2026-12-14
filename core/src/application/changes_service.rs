//! Caso de uso da aba Alterações: o diff de cada repositório das execuções da conversa.
use std::collections::HashMap;
use std::sync::Arc;

use crate::application::error::AppError;
use crate::application::ports::ConversationRepository;
use crate::application::repository_service::RepositoryService;
use crate::domain::changes::{ChangesRange, RepositoryChanges};
use crate::domain::locale::tr;
use crate::domain::repository::latest_per_branch;

pub struct ChangesService {
    conversations: Arc<dyn ConversationRepository>,
    repositories: Arc<RepositoryService>,
}

impl ChangesService {
    pub fn new(conversations: Arc<dyn ConversationRepository>, repositories: Arc<RepositoryService>) -> Self {
        Self { conversations, repositories }
    }

    /// Alterações dos repositórios de todas as execuções da conversa, uma vez por projeto e branch (vazio numa conversa
    /// sem repositórios), no intervalo pedido para cada projeto (sem pedido, da base até a versão atual). Uma execução
    /// que mexe só em parte dos repositórios não esconde os das anteriores, como na aba MRs.
    pub async fn list(&self, conversation_id: &str, ranges: &HashMap<String, ChangesRange>) -> Result<Vec<RepositoryChanges>, AppError> {
        self.conversations
            .get(conversation_id)
            .map_err(AppError::Internal)?
            .ok_or_else(|| AppError::NotFound(format!("{} '{conversation_id}'", tr("conversa", "conversation"))))?;
        let repositories = latest_per_branch(self.conversations.run_repositories(conversation_id).map_err(AppError::Internal)?);
        Ok(self.repositories.changes(&repositories, ranges).await)
    }
}
