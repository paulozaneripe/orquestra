//! Painel Acompanhar execuções: uma linha por conversa de fila, com a execução mais recente dela e os totais de todas.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::conversation::MessageStatus;
use crate::domain::orchestration::{Run, RunActivity, StepKind, Verdict};

/// Conversa de fila no painel. `steps` traz as respostas dos agentes sem o texto: com elas a tela mostra cada agente como
/// na coluna da fila e os votos do painel de juízes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOverview {
    pub conversation_id: String,
    pub title: String,
    pub queue_id: Option<String>,
    /// A execução mais recente da conversa.
    pub run: Run,
    pub activity: RunActivity,
    /// Tokens das respostas dos agentes em todas as execuções da conversa (entrada e saída de cada resposta).
    pub tokens: u64,
    /// Tempo de todas as execuções da conversa, do início à última atualização de cada uma.
    pub elapsed_ms: u64,
    pub steps: Vec<RunStep>,
}

/// Resposta de um agente numa execução, sem o texto.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStep {
    pub agent_id: String,
    pub run_id: String,
    pub step: Option<StepKind>,
    pub verdict: Option<Verdict>,
    pub status: MessageStatus,
}

/// Conversas em cada situação, para os contadores do filtro (sempre de todas, qualquer que seja o filtro).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunActivityCounts {
    pub running: usize,
    pub waiting_for_user: usize,
    pub done: usize,
    pub stopped: usize,
}

impl RunActivityCounts {
    pub fn add(&mut self, activity: RunActivity) {
        let count = match activity {
            RunActivity::Running => &mut self.running,
            RunActivity::WaitingForUser => &mut self.waiting_for_user,
            RunActivity::Done => &mut self.done,
            RunActivity::Stopped => &mut self.stopped,
        };
        *count += 1;
    }
}

/// Posição no painel (execução atualizada mais recentemente primeiro): a próxima página começa depois dela.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOverviewCursor {
    pub updated_at: DateTime<Utc>,
    pub conversation_id: String,
}

impl RunOverviewCursor {
    pub fn of(overview: &RunOverview) -> Self {
        Self { updated_at: overview.run.updated_at, conversation_id: overview.conversation_id.clone() }
    }

    /// A conversa vem depois desta posição na ordem do painel.
    pub fn precedes(&self, overview: &RunOverview) -> bool {
        (overview.run.updated_at, overview.conversation_id.as_str()) < (self.updated_at, self.conversation_id.as_str())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOverviewPage {
    pub items: Vec<RunOverview>,
    pub counts: RunActivityCounts,
    /// `None` = não há mais conversas nesse filtro.
    pub next_cursor: Option<RunOverviewCursor>,
}
