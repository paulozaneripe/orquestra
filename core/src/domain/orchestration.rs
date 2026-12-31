//! Orquestração de uma fila: a execução (Run) que leva o pedido do usuário pelos agentes, na ordem da fila,
//! e as regras de aprovação do plano, de veredito, de volta ao Desenvolvedor e de bloqueio.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::agent::{AgentProfile, AgentRole};
use crate::domain::conversation::new_id;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::queue::QueueFlow;
use crate::domain::recovery::{no_recovery_awaiting, OrchestratorLlm, PendingRecovery, Trouble};
use crate::domain::repository::{BranchChoice, RunRepository, WorkCopyState};

/// Linha que o Testador e cada juiz escrevem no fim da resposta (as instruções e o leitor usam a mesma). Estas são as
/// palavras em português; as em inglês estão em `VERDICT_MARKERS`.
pub const VERDICT_PREFIX: &str = "VEREDITO:";
pub const APPROVED_WORD: &str = "APROVADO";
pub const REJECTED_WORD: &str = "REPROVADO";

/// Linha com que o Desenvolvedor avisa um bloqueio e com que o agente que resolve diz o que decidiu (as instruções e o
/// leitor usam as mesmas palavras). Em português; as em inglês estão em `BLOCKER_MARKERS`.
pub const BLOCKER_PREFIX: &str = "BLOQUEIO:";
pub const BLOCKER_FOUND_WORD: &str = "ENCONTRADO";
pub const BLOCKER_RESOLVED_WORD: &str = "RESOLVIDO";
pub const BLOCKER_ASK_WORD: &str = "PERGUNTAR";

/// Linha com que o Planejador diz se o plano tem dúvidas para o usuário, quando a fila só pede a aprovação com dúvidas
/// (as instruções e o leitor usam as mesmas palavras). Em português; as em inglês estão em `PLAN_MARKERS`.
pub const PLAN_PREFIX: &str = "PLANO:";
pub const PLAN_READY_WORD: &str = "PRONTO";
pub const PLAN_DOUBTS_WORD: &str = "DÚVIDAS";

/// Linha com que um agente diz se o resultado dele tem dúvidas para o usuário, quando a fila só pede a aprovação do
/// resultado com dúvidas (as instruções e o leitor usam as mesmas palavras). Em português; as em inglês estão em
/// `RESULT_MARKERS`.
pub const RESULT_PREFIX: &str = "RESULTADO:";
pub const RESULT_READY_WORD: &str = "PRONTO";
pub const RESULT_DOUBTS_WORD: &str = "DÚVIDAS";

/// Palavras da linha de veredito num idioma.
pub struct VerdictMarker {
    pub prefix: &'static str,
    pub approved: &'static str,
    pub rejected: &'static str,
}

/// Palavras da linha de bloqueio num idioma.
pub struct BlockerMarker {
    pub prefix: &'static str,
    pub found: &'static str,
    pub resolved: &'static str,
    pub ask: &'static str,
}

/// Palavras da linha do plano num idioma.
pub struct PlanMarker {
    pub prefix: &'static str,
    pub ready: &'static str,
    pub doubts: &'static str,
}

/// Palavras da linha do resultado num idioma.
pub struct ResultMarker {
    pub prefix: &'static str,
    pub ready: &'static str,
    pub doubts: &'static str,
}

/// As linhas de marcação em cada idioma (português primeiro). As instruções pedem as do idioma em uso; o leitor aceita as
/// de todos, qualquer que seja o idioma: conversas antigas e modelos que misturam idiomas continuam valendo.
pub const VERDICT_MARKERS: [VerdictMarker; 2] = [
    VerdictMarker { prefix: VERDICT_PREFIX, approved: APPROVED_WORD, rejected: REJECTED_WORD },
    VerdictMarker { prefix: "VERDICT:", approved: "APPROVED", rejected: "REJECTED" },
];
pub const BLOCKER_MARKERS: [BlockerMarker; 2] = [
    BlockerMarker { prefix: BLOCKER_PREFIX, found: BLOCKER_FOUND_WORD, resolved: BLOCKER_RESOLVED_WORD, ask: BLOCKER_ASK_WORD },
    BlockerMarker { prefix: "BLOCKER:", found: "FOUND", resolved: "RESOLVED", ask: "ASK" },
];
pub const PLAN_MARKERS: [PlanMarker; 2] = [
    PlanMarker { prefix: PLAN_PREFIX, ready: PLAN_READY_WORD, doubts: PLAN_DOUBTS_WORD },
    PlanMarker { prefix: "PLAN:", ready: "READY", doubts: "QUESTIONS" },
];
pub const RESULT_MARKERS: [ResultMarker; 2] = [
    ResultMarker { prefix: RESULT_PREFIX, ready: RESULT_READY_WORD, doubts: RESULT_DOUBTS_WORD },
    ResultMarker { prefix: "RESULT:", ready: "READY", doubts: "QUESTIONS" },
];

/// Posição do idioma em uso nas listas de marcação.
fn marker_index() -> usize {
    match locale() {
        Locale::PtBr => 0,
        Locale::En => 1,
    }
}

/// Linha de veredito que as instruções pedem, no idioma em uso.
pub fn verdict_marker() -> &'static VerdictMarker {
    &VERDICT_MARKERS[marker_index()]
}

/// Linha de bloqueio que as instruções pedem, no idioma em uso.
pub fn blocker_marker() -> &'static BlockerMarker {
    &BLOCKER_MARKERS[marker_index()]
}

/// Linha do plano que as instruções pedem, no idioma em uso.
pub fn plan_marker() -> &'static PlanMarker {
    &PLAN_MARKERS[marker_index()]
}

/// Linha do resultado que as instruções pedem, no idioma em uso.
pub fn result_marker() -> &'static ResultMarker {
    &RESULT_MARKERS[marker_index()]
}

/// Recusa de aprovar ou encerrar quando a execução não está parada esperando a aprovação de um resultado.
pub fn no_step_awaiting() -> &'static str {
    tr(
        "Não há resultado aguardando a sua aprovação nesta conversa.",
        "There is no result awaiting your approval in this conversation.",
    )
}

/// Recusa de aprovar um resultado que não é o que a execução espera (outro já o substituiu, ou a tela estava atrasada).
pub fn stale_step_result() -> &'static str {
    tr(
        "Este resultado não é mais o que a fila espera: aprove o mais recente.",
        "This result is no longer the one the queue is waiting on: approve the latest one.",
    )
}

/// Recusa de aprovar, descartar ou ajustar quando a execução não está parada no plano.
pub fn no_plan_awaiting() -> &'static str {
    tr("Não há plano aguardando aprovação nesta conversa.", "There is no plan awaiting approval in this conversation.")
}

/// Recusa de encerrar quando a execução não está parada esperando a resposta sobre um bloqueio.
pub fn no_blocker_awaiting() -> &'static str {
    tr("Não há bloqueio aguardando a sua resposta nesta conversa.", "There is no blocker awaiting your answer in this conversation.")
}

pub fn no_failed_run() -> &'static str {
    tr("Não há execução com falha para continuar nesta conversa.", "There is no failed run to continue in this conversation.")
}

/// Recusa de mandar a mensagem a um agente que não está na execução.
pub fn agent_not_in_run() -> &'static str {
    tr("Esse agente não está nesta execução.", "That agent is not in this run.")
}

/// Recusa de escolher quem resolve um bloqueio quando o pedido não está parado num bloqueio do Desenvolvedor.
pub fn no_developer_blocker() -> &'static str {
    tr(
        "Esta execução não está parada num bloqueio do Desenvolvedor: escolha seguir a fila ou voltar.",
        "This run isn't stopped at a Developer blocker: choose to follow the queue or to go back.",
    )
}

/// Recusa de mandar a mensagem a um agente quando a execução não está parada (anda ou espera o plano ou um bloqueio).
pub fn run_not_stopped() -> &'static str {
    tr(
        "A fila está em andamento ou esperando você: a mensagem vai para quem está na vez.",
        "The queue is running or waiting for you: the message goes to whoever's turn it is.",
    )
}

/// Como a execução segue depois do agente que o usuário escolheu para receber a mensagem. As chaves são contrato com a
/// interface: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AfterRecipient {
    /// Os agentes seguintes da fila atuam depois dele, como de costume.
    #[default]
    FollowQueue,
    /// Só ele atua; depois a execução volta a onde estava (`ReturnPoint`), sem os seguintes atuarem de novo.
    ReturnToPrevious,
    /// Com o pedido parado num bloqueio do Desenvolvedor: ele resolve o bloqueio com a mensagem (qualquer agente da fila,
    /// também o Publicador e quem vem depois dele) e o Desenvolvedor retoma a implementação.
    ResolveBlocker,
}

/// Até onde vai um pedido novo dirigido a um agente da fila. As chaves são contrato com a interface e com o banco: não
/// renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RequestReach {
    /// Só o agente escolhido atua, mesmo sem repositório.
    OnlyAgent,
    /// A fila do começo até ele: quem vem depois não atua.
    UpToAgent,
    /// Dele em diante, até o fim do pedido (com o Planejador antes, se ainda não há onde trabalhar).
    FromAgent,
}

/// Pedido novo dirigido a um agente: a execução leva só a fatia da fila que ele pede. Sem escopo, o pedido é da fila
/// inteira. Durante a tarefa com escopo, as ferramentas de publicação continuam bloqueadas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestScope {
    pub agent_id: String,
    pub reach: RequestReach,
    /// A chamada direta pediu a fila até o fim. Só a etapa separada do Publicador pode enviar o trabalho.
    #[serde(default)]
    pub follow_to_end: bool,
}

impl RequestScope {
    /// Somente FromAgent pode precisar de planejamento adicional para escolher repositório e branch.
    pub fn agents_of(&self, request: &[AgentProfile], has_context: bool) -> Result<Vec<String>, String> {
        let index = request.iter().position(|agent| agent.id == self.agent_id);
        let index = index.ok_or_else(|| scope_agent_outside_request().to_string())?;
        let ids = |agents: &[AgentProfile]| agents.iter().map(|agent| agent.id.clone()).collect::<Vec<_>>();
        if self.reach == RequestReach::UpToAgent {
            return Ok(ids(&request[..=index]));
        }
        let agent = &request[index];
        if self.reach == RequestReach::OnlyAgent {
            return Ok(vec![agent.id.clone()]);
        }
        let slice = ids(&request[index..]);
        if agent.role == AgentRole::Planner || has_context {
            return Ok(slice);
        }
        let planner = request.iter().find(|agent| agent.role == AgentRole::Planner).ok_or_else(|| no_planner_for_scope(&agent.name))?;
        // O Planejador vai uma vez só, mesmo numa fila que o põe depois do agente.
        Ok(std::iter::once(planner.id.clone()).chain(slice.into_iter().filter(|id| *id != planner.id)).collect())
    }
}

fn scope_agent_outside_request() -> &'static str {
    tr(
        "O agente escolhido não está entre os que atendem um pedido nesta fila (o Publicador e quem vem depois dele só atuam \
         ao publicar).",
        "The chosen agent isn't one of those who handle a request in this queue (the Publisher and those after it only act \
         when publishing).",
    )
}

fn no_planner_for_scope(name: &str) -> String {
    match locale() {
        Locale::PtBr => format!(
            "Sem um trabalho anterior nesta conversa, {name} não sabe em que repositório trabalhar, e a fila não tem o Planejador \
             para escolher. Mande o pedido para a fila inteira."
        ),
        Locale::En => format!(
            "Without earlier work in this conversation, {name} doesn't know which repository to work in, and the queue has no \
             Planner to choose it. Send the request to the whole queue."
        ),
    }
}

/// Onde a execução estava quando o usuário mandou a mensagem a um agente com volta: depois dele, ela volta para cá.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnPoint {
    pub next_index: usize,
    pub status: RunStatus,
}

/// Estado da execução. As chaves são contrato persistido (banco e interface): não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    /// O Planejador terminou: a fila espera o usuário aprovar o plano ou pedir ajuste.
    AwaitingPlanApproval,
    /// Passou pelo Testador e pelo Revisor (os que a fila tiver).
    Approved,
    /// Reprovada depois de esgotar as voltas ao Desenvolvedor (ou sem Desenvolvedor para voltar).
    Rejected,
    /// Terminou sem etapa de verificação na fila (nada a aprovar ou reprovar).
    Completed,
    Cancelled,
    /// Um agente falhou (provedor fora do ar, chave inválida...).
    Failed,
    /// Entrega feita: commit, push e MR de cada repositório (execução de entrega).
    Delivered,
    /// O agente que resolve bloqueios precisa do usuário: a execução espera a resposta no chat.
    AwaitingBlockerAnswer,
    /// O Desenvolvedor ficou bloqueado e o usuário encerrou o problema no cartão.
    Blocked,
    /// Um agente terminou e a fila pede ao usuário a aprovação do resultado dele (`ResultApproval`): aprovar segue a fila,
    /// uma mensagem pede ajuste (ele refaz) e encerrar cancela.
    AwaitingStepApproval,
    /// Um agente reprovou ou bloqueou e a fila espera o usuário decidir quem refaz (`PendingRecovery`): no "Quando der
    /// errado" que pergunta antes, ou com o Orquestrador pedindo o usuário, sem resposta ou depois de
    /// algumas voltas seguidas.
    AwaitingRecovery,
}

impl RunStatus {
    pub const ALL: [RunStatus; 12] = [
        RunStatus::Running,
        RunStatus::AwaitingPlanApproval,
        RunStatus::Approved,
        RunStatus::Rejected,
        RunStatus::Completed,
        RunStatus::Cancelled,
        RunStatus::Failed,
        RunStatus::Delivered,
        RunStatus::AwaitingBlockerAnswer,
        RunStatus::Blocked,
        RunStatus::AwaitingStepApproval,
        RunStatus::AwaitingRecovery,
    ];

    pub fn key(self) -> &'static str {
        match self {
            RunStatus::Running => "running",
            RunStatus::AwaitingPlanApproval => "awaitingPlanApproval",
            RunStatus::Approved => "approved",
            RunStatus::Rejected => "rejected",
            RunStatus::Completed => "completed",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Failed => "failed",
            RunStatus::Delivered => "delivered",
            RunStatus::AwaitingBlockerAnswer => "awaitingBlockerAnswer",
            RunStatus::Blocked => "blocked",
            RunStatus::AwaitingStepApproval => "awaitingStepApproval",
            RunStatus::AwaitingRecovery => "awaitingRecovery",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

}

/// Em que pé a execução está (`Run::activity`): o filtro e os contadores do painel Acompanhar execuções. Valores
/// serializados são contrato com a interface: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunActivity {
    Running,
    WaitingForUser,
    Done,
    Stopped,
}

/// O que a mensagem de um agente representa na execução. Chaves persistidas: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StepKind {
    Plan,
    Implementation,
    Test,
    /// Agente personalizado: contribui com o seu papel, sem veredito.
    Contribution,
    /// Primeira avaliação de um juiz do Revisor, sem ver os outros.
    JudgeReview,
    /// Voto final do juiz depois de ver os votos dos demais.
    JudgeDebate,
    /// Resultado do painel, calculado pelo núcleo (sem LLM).
    Verdict,
    /// Commit, push e MR das cópias, pedidos pelo usuário depois da aprovação.
    Delivery,
    /// O agente que resolve bloqueios analisa o bloqueio do Desenvolvedor (e a resposta do usuário, quando perguntou).
    BlockerResolution,
}

impl StepKind {
    pub const ALL: [StepKind; 9] = [
        StepKind::Plan,
        StepKind::Implementation,
        StepKind::Test,
        StepKind::Contribution,
        StepKind::JudgeReview,
        StepKind::JudgeDebate,
        StepKind::Verdict,
        StepKind::Delivery,
        StepKind::BlockerResolution,
    ];

    pub fn key(self) -> &'static str {
        match self {
            StepKind::Plan => "plan",
            StepKind::Implementation => "implementation",
            StepKind::Test => "test",
            StepKind::Contribution => "contribution",
            StepKind::JudgeReview => "judgeReview",
            StepKind::JudgeDebate => "judgeDebate",
            StepKind::Verdict => "verdict",
            StepKind::Delivery => "delivery",
            StepKind::BlockerResolution => "blockerResolution",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// Nome da etapa para os outros agentes e para a tela.
    pub fn label(self) -> &'static str {
        match self {
            StepKind::Plan => tr("plano", "plan"),
            StepKind::Implementation => tr("implementação", "implementation"),
            StepKind::Test => tr("testes", "tests"),
            StepKind::Contribution => tr("contribuição", "contribution"),
            StepKind::JudgeReview => tr("avaliação", "review"),
            StepKind::JudgeDebate => "debate",
            StepKind::Verdict => tr("veredito do painel", "panel verdict"),
            StepKind::Delivery => tr("publicação", "publishing"),
            StepKind::BlockerResolution => tr("bloqueio", "blocker"),
        }
    }

    /// Etapas que terminam com a linha de veredito.
    pub fn expects_verdict(self) -> bool {
        matches!(self, StepKind::Test | StepKind::JudgeReview | StepKind::JudgeDebate)
    }
}

/// Veredito do Testador, de um juiz ou do painel. Chaves persistidas: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Approved,
    Rejected,
}

impl Verdict {
    pub fn key(self) -> &'static str {
        match self {
            Verdict::Approved => "approved",
            Verdict::Rejected => "rejected",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Verdict::Approved, Verdict::Rejected].into_iter().find(|v| v.key() == key)
    }

    /// Lê a última linha "VEREDITO: APROVADO|REPROVADO" (ou "VERDICT: APPROVED|REJECTED") da resposta (com ou sem negrito,
    /// crase ou título), em qualquer idioma. Sem essa linha o agente não decidiu: a regra de quem chama trata como
    /// reprovado (`or_rejected`).
    pub fn parse(text: &str) -> Option<Verdict> {
        let prefixes = VERDICT_MARKERS.map(|marker| marker.prefix);
        last_marked_value(text, &prefixes, |value| {
            if VERDICT_MARKERS.iter().any(|marker| value.starts_with(marker.approved)) {
                Some(Verdict::Approved)
            } else if VERDICT_MARKERS.iter().any(|marker| value.starts_with(marker.rejected)) {
                Some(Verdict::Rejected)
            } else {
                None
            }
        })
    }

    /// Veredito ausente conta como reprovação: só passa o que foi aprovado de forma explícita.
    pub fn or_rejected(verdict: Option<Verdict>) -> Verdict {
        verdict.unwrap_or(Verdict::Rejected)
    }

    /// Resultado do painel: maioria aprova; empate (ou maioria contra) reprova.
    pub fn of_panel(votes: &[Verdict]) -> Verdict {
        let approvals = votes.iter().filter(|v| **v == Verdict::Approved).count();
        if approvals * 2 > votes.len() {
            Verdict::Approved
        } else {
            Verdict::Rejected
        }
    }
}

/// Valor da última linha "PREFIXO: VALOR" (com qualquer um dos prefixos) que `read` reconhece (com ou sem negrito, crase
/// ou título), já em maiúsculas.
fn last_marked_value<T>(text: &str, prefixes: &[&str], read: impl Fn(&str) -> Option<T>) -> Option<T> {
    text.lines().rev().find_map(|line| {
        let line = line.trim().trim_start_matches(['#', '>', '-', ' ']).replace(['*', '`', '_'], "");
        let line = line.trim().to_uppercase();
        let value = prefixes.iter().find_map(|prefix| line.strip_prefix(prefix))?.trim().to_string();
        read(&value)
    })
}

/// O que a vez de um agente diz sobre um bloqueio: o Desenvolvedor avisa que encontrou; quem resolve diz se o
/// Desenvolvedor segue ou se o usuário precisa responder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockerSignal {
    Found,
    Resolved,
    AskUser,
}

impl BlockerSignal {
    /// Lê a última linha "BLOQUEIO: ENCONTRADO|RESOLVIDO|PERGUNTAR" (ou "BLOCKER: FOUND|RESOLVED|ASK") da resposta, em
    /// qualquer idioma.
    pub fn parse(text: &str) -> Option<BlockerSignal> {
        let prefixes = BLOCKER_MARKERS.map(|marker| marker.prefix);
        last_marked_value(text, &prefixes, |value| {
            if BLOCKER_MARKERS.iter().any(|marker| value.starts_with(marker.found)) {
                Some(BlockerSignal::Found)
            } else if BLOCKER_MARKERS.iter().any(|marker| value.starts_with(marker.resolved)) {
                Some(BlockerSignal::Resolved)
            } else if BLOCKER_MARKERS.iter().any(|marker| value.starts_with(marker.ask)) {
                Some(BlockerSignal::AskUser)
            } else {
                None
            }
        })
    }

    /// O que conta em cada etapa: na implementação, só o aviso de bloqueio (sem a linha, o Desenvolvedor concluiu); na
    /// resolução, se segue ou pergunta. Quem resolve e não decide pergunta: na dúvida, o usuário decide.
    pub fn of_step(step: StepKind, text: &str) -> Option<BlockerSignal> {
        match step {
            StepKind::Implementation => Self::parse(text).filter(|signal| *signal == BlockerSignal::Found),
            StepKind::BlockerResolution => match Self::parse(text) {
                Some(BlockerSignal::Resolved) => Some(BlockerSignal::Resolved),
                _ => Some(BlockerSignal::AskUser),
            },
            _ => None,
        }
    }
}

/// O que o Planejador diz do plano: pronto para seguir ou com dúvidas que só o usuário decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanSignal {
    Ready,
    Doubts,
}

impl PlanSignal {
    /// Lê a última linha "PLANO: PRONTO|DÚVIDAS" (ou "PLAN: READY|QUESTIONS") da resposta, em qualquer idioma. Sem a
    /// linha (ou com outra palavra), conta como dúvida: na incerteza, o usuário decide.
    pub fn parse(text: &str) -> PlanSignal {
        let prefixes = PLAN_MARKERS.map(|marker| marker.prefix);
        let is_ready =
            last_marked_value(text, &prefixes, |value| Some(PLAN_MARKERS.iter().any(|marker| value.starts_with(marker.ready)))).unwrap_or(false);
        if is_ready { PlanSignal::Ready } else { PlanSignal::Doubts }
    }
}

/// O que um agente diz do resultado dele: pronto para a fila seguir ou com dúvidas que só o usuário decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultSignal {
    Ready,
    Doubts,
}

impl ResultSignal {
    /// Lê a última linha "RESULTADO: PRONTO|DÚVIDAS" (ou "RESULT: READY|QUESTIONS") da resposta, em qualquer idioma. Sem a
    /// linha (ou com outra palavra), conta como dúvida: na incerteza, o usuário decide.
    pub fn parse(text: &str) -> ResultSignal {
        let prefixes = RESULT_MARKERS.map(|marker| marker.prefix);
        let is_ready =
            last_marked_value(text, &prefixes, |value| Some(RESULT_MARKERS.iter().any(|marker| value.starts_with(marker.ready)))).unwrap_or(false);
        if is_ready { ResultSignal::Ready } else { ResultSignal::Doubts }
    }

    /// Sinal de várias respostas (os juízes do painel): pronto só se todas estiverem prontas.
    pub fn of_all(signals: impl IntoIterator<Item = ResultSignal>) -> ResultSignal {
        if signals.into_iter().all(|signal| signal == ResultSignal::Ready) { ResultSignal::Ready } else { ResultSignal::Doubts }
    }
}

/// Resultado que espera a aprovação do usuário: de quem é e a mensagem que o traz (aprovar outra é recusado).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AwaitingStep {
    pub agent_id: String,
    pub message_id: String,
}

/// Para que serve a execução. Chaves persistidas: não renomear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RunKind {
    /// O pedido passando pela fila (plano, implementação, verificação).
    #[default]
    Task,
    /// Publicação pedida pelo usuário: o Publicador faz commit, push, abre o MR de cada repositório e comenta no YouTrack.
    /// A chave persistida continua "delivery".
    Delivery,
}

impl RunKind {
    pub fn key(self) -> &'static str {
        match self {
            RunKind::Task => "task",
            RunKind::Delivery => "delivery",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [RunKind::Task, RunKind::Delivery].into_iter().find(|kind| kind.key() == key)
    }
}

/// Recusa de entregar quando a conversa não tem o que entregar.
pub fn nothing_to_deliver() -> &'static str {
    tr(
        "Não há o que publicar nesta conversa: a publicação vem depois de uma execução aprovada, com repositórios.",
        "There is nothing to publish in this conversation: publishing comes after an approved run, with repositories.",
    )
}

/// Publicação confirmada que veio antes de um pedido. Enquanto o pedido não mudar nada (parou antes de abrir as cópias),
/// o Publicador e os agentes depois dele ainda recebem mensagens, sobre essa publicação (`Run::reopened`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousPublication {
    pub run_id: String,
    /// Uma retomada explícita mantém as branches da entrega ao recalcular o plano.
    #[serde(default)]
    pub revising: bool,
    /// Agentes daquela publicação, na ordem (os do pedido, o Publicador e os que vêm depois dele).
    pub agent_ids: Vec<String>,
}

/// Uma passagem do pedido pela fila. Guarda os agentes do início (editar a fila depois não muda esta execução)
/// e a posição do próximo a atuar, o que permite parar no plano e continuar depois, inclusive após fechar o app.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub kind: RunKind,
    pub status: RunStatus,
    /// Agentes da fila no início da execução, na ordem de atuação.
    pub agent_ids: Vec<String>,
    /// Posição (em `agent_ids`) do próximo agente a atuar.
    pub next_index: usize,
    /// Quantas vezes uma reprovação já fez alguém refazer o trabalho.
    pub developer_returns: u8,
    /// Quantos bloqueios o Desenvolvedor já mandou para trás nesta execução.
    pub blocker_returns: u8,
    /// Voltas seguidas (reprovações e bloqueios) desde a última participação do usuário (o limite é
    /// `QueueFlow::max_unattended_returns`).
    pub unattended_returns: u8,
    /// Quem costuma resolver os bloqueios do Desenvolvedor (o agente antes dele na fila, guardado no início).
    pub blocker_resolver_id: Option<String>,
    /// Há um bloqueio em análise: a próxima vez de quem resolve é a resolução dele (e não a etapa do papel).
    pub has_open_blocker: bool,
    /// Quem o usuário escolheu para resolver o bloqueio em análise (`AfterRecipient::ResolveBlocker`), no lugar de
    /// `blocker_resolver_id`. Pode estar fora do pedido (o Publicador ou quem vem depois dele): atua sem ocupar a vez do
    /// Desenvolvedor, que retoma depois.
    pub chosen_resolver_id: Option<String>,
    /// `chosen_resolver_id` veio do Orquestrador ("Quando der errado"), não do usuário: quem resolve recebe a tarefa comum
    /// de resolução. Não é gravado: uma execução em andamento vira cancelada ao reabrir o app.
    #[serde(skip)]
    pub orchestrator_chose_resolver: bool,
    /// Repositórios da tarefa (escolhidos no plano ou herdados da execução anterior), cada um com a sua cópia isolada.
    pub repositories: Vec<RunRepository>,
    /// Na publicação: o núcleo confirmou o MR de cada repositório depois do Publicador. Daí em diante atuam os agentes
    /// que vêm depois dele na fila, e a publicação não é refeita.
    pub is_published: bool,
    /// Mensagem a um agente com volta (`AfterRecipient::ReturnToPrevious`): para onde a execução volta depois dele. Fica
    /// numa falha dele, para o "Continuar" ainda voltar.
    pub return_point: Option<ReturnPoint>,
    /// A fila tinha o Publicador no início: o trabalho aprovado pode ser publicado. Sem ele, a fila termina no último agente.
    pub publishes: bool,
    /// No pedido: a publicação confirmada que veio antes dele (`PreviousPublication`).
    pub previous_publication: Option<PreviousPublication>,
    /// Onde a fila para e espera o usuário, como estava no início da execução: editar a fila vale para a próxima.
    pub flow: QueueFlow,
    /// O resultado que espera a aprovação do usuário (`RunStatus::AwaitingStepApproval`); a vez continua no agente dele.
    pub awaiting_step: Option<AwaitingStep>,
    /// Pedido dirigido a um agente (`RequestScope`): a execução leva só a fatia dele e não publica. `None` = a fila inteira.
    pub scope: Option<RequestScope>,
    /// Pedido só de consulta: os agentes leem e respondem, sem alterar arquivos (as ferramentas seguem o modo Só planejar) e
    /// sem publicar.
    #[serde(default)]
    pub read_only: bool,
    /// O problema que espera o usuário decidir quem refaz (`RunStatus::AwaitingRecovery`).
    pub pending_recovery: Option<PendingRecovery>,
    /// O LLM do Orquestrador do pedido (o das Configurações quando ele começou): é ele quem decide quando algo dá errado.
    pub orchestrator: Option<OrchestratorLlm>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Run {
    pub fn new(agent_ids: Vec<String>) -> Self {
        let now = Utc::now();
        Self {
            id: new_id(),
            kind: RunKind::Task,
            status: RunStatus::Running,
            agent_ids,
            next_index: 0,
            developer_returns: 0,
            blocker_returns: 0,
            unattended_returns: 0,
            blocker_resolver_id: None,
            has_open_blocker: false,
            chosen_resolver_id: None,
            orchestrator_chose_resolver: false,
            repositories: Vec::new(),
            is_published: false,
            return_point: None,
            publishes: true,
            previous_publication: None,
            flow: QueueFlow::default(),
            awaiting_step: None,
            scope: None,
            read_only: false,
            pending_recovery: None,
            orchestrator: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Execução nova que continua a anterior da conversa: os mesmos repositórios e branches (o Planejador pode trocar), e
    /// as cópias que não saíram são reaproveitadas.
    pub fn continuing(agent_ids: Vec<String>, previous: Option<&Run>) -> Self {
        let mut run = Self::new(agent_ids);
        run.flow = previous.map(|previous| previous.flow.clone()).unwrap_or_default();
        run.repositories = previous.map(|previous| previous.repositories.iter().map(RunRepository::continued).collect()).unwrap_or_default();
        run.previous_publication = previous.and_then(Run::publication_ahead);
        if let Some(publication) = &mut run.previous_publication {
            publication.revising = false;
        }
        run
    }

    /// A publicação confirmada que o pedido depois desta execução ainda alcança: esta, se for uma publicação confirmada; a
    /// que este pedido guardava, se ele parou antes de mudar algo (um pedido interrompido não esconde a publicação).
    fn publication_ahead(&self) -> Option<PreviousPublication> {
        if self.kind == RunKind::Delivery && self.is_published {
            return Some(PreviousPublication { run_id: self.id.clone(), agent_ids: self.agent_ids.clone(), revising: false });
        }
        self.previous_publication.clone().filter(|_| self.stopped_before_changes())
    }

    /// Pedido interrompido ou que falhou antes de abrir as cópias isoladas: nenhum agente mudou o código.
    pub fn stopped_before_changes(&self) -> bool {
        self.kind == RunKind::Task
            && matches!(self.status, RunStatus::Cancelled | RunStatus::Failed)
            && self.repositories.iter().all(|repository| repository.copy_state == WorkCopyState::Pending)
    }

    /// Troca quem vem depois do Publicador (na posição `publisher`) por `after`: na publicação confirmada valem os agentes que a
    /// fila tem hoje depois dele (um agente criado ou tirado depois de publicar). O ponto em que ela estava segue no fim.
    pub fn follow_after_publication(&mut self, publisher: usize, after: Vec<String>) {
        let previous_len = self.agent_ids.len();
        self.agent_ids.truncate(publisher + 1);
        self.agent_ids.extend(after);
        let len = self.agent_ids.len();
        let moved = |index: usize| if index >= previous_len { len } else { index.min(len) };
        self.next_index = moved(self.next_index);
        if let Some(point) = &mut self.return_point {
            point.next_index = moved(point.next_index);
        }
    }

    /// A publicação confirmada de volta como a execução da conversa, para uma mensagem ao Publicador ou a quem vem depois
    /// dele: outro id (passa a ser a mais recente), as cópias por reabrir e sem volta pendente.
    pub fn reopened(&self) -> Self {
        let now = Utc::now();
        Self {
            id: new_id(),
            repositories: self.repositories.iter().map(RunRepository::continued).collect(),
            return_point: None,
            previous_publication: None,
            created_at: now,
            updated_at: now,
            ..self.clone()
        }
    }

    /// Publicação da execução anterior pelo Publicador, nas mesmas cópias e branches. A fila inteira continua na execução
    /// (a coluna mostra todos): quem já atuou fica para trás, a vez é do Publicador e depois dele vêm os agentes que a fila
    /// põe depois da publicação (`after_publication`). A regra de quando cabe fica em `can_deliver`.
    pub fn delivering(publisher_id: String, after_publication: Vec<String>, previous: &Run) -> Self {
        // Numa nova tentativa, a execução anterior já tem o Publicador e quem vem depois: eles não entram duas vezes.
        let task_agents = previous.agent_ids.iter().position(|id| *id == publisher_id).unwrap_or(previous.agent_ids.len());
        let mut agent_ids: Vec<String> = previous.agent_ids[..task_agents].to_vec();
        let publisher_index = agent_ids.len();
        agent_ids.push(publisher_id);
        agent_ids.extend(after_publication);
        let mut run = Self::continuing(agent_ids, Some(previous));
        run.next_index = publisher_index;
        run.kind = RunKind::Delivery;
        run
    }

    /// Tanto a fila inteira como a continuação explícita chegam à etapa do Publicador.
    pub fn reaches_publisher(&self) -> bool {
        self.kind == RunKind::Task && self.publishes && !self.read_only
            && self.scope.as_ref().is_none_or(|scope| scope.follow_to_end)
    }

    /// Cabe entregar depois de uma execução aprovada (ou concluída, numa fila sem verificação) de uma fila com o Publicador
    /// e com repositórios, e
    /// de novo depois de uma entrega que falhou ou foi cancelada antes de a publicação ser confirmada (confirmada, refazer
    /// duplicaria o MR e o comentário). A tela usa a mesma regra para mostrar o botão.
    pub fn can_deliver(&self) -> bool {
        let finished = match self.kind {
            RunKind::Task => matches!(self.status, RunStatus::Approved | RunStatus::Completed),
            RunKind::Delivery => matches!(self.status, RunStatus::Failed | RunStatus::Cancelled) && !self.is_published,
        };
        finished && self.publishes && !self.repositories.is_empty()
    }

    /// O núcleo confirmou o MR de cada repositório: a vez passa a quem vem depois do Publicador.
    pub fn confirm_publication(&mut self) {
        self.is_published = true;
        self.advance();
    }

    /// Etapa de quem atua nesta execução: na entrega, a entrega (depois da publicação confirmada, a etapa do papel de
    /// quem vem depois do Publicador); com um bloqueio em análise, quem resolve resolve; senão, a etapa do papel.
    pub fn step_for(&self, agent_id: &str, role_step: StepKind) -> StepKind {
        if self.kind == RunKind::Delivery && !self.is_published {
            StepKind::Delivery
        } else if self.has_open_blocker && self.resolver_of_open_blocker() == Some(agent_id) {
            StepKind::BlockerResolution
        } else {
            role_step
        }
    }

    /// Branches escolhidas pelo usuário no cartão do plano. Só projetos do plano: trocar de projeto é um ajuste.
    pub fn choose_branches(&mut self, choices: &[BranchChoice]) -> Result<(), String> {
        for choice in choices {
            let repository = self.repositories.iter_mut().find(|r| r.is_project(&choice.project)).ok_or_else(|| match locale() {
                Locale::PtBr => format!("O projeto {} não está no plano: para trocar de projeto, peça um ajuste ao Planejador.", choice.project),
                Locale::En => format!("Project {} is not in the plan: to change projects, ask the Planner for an adjustment.", choice.project),
            })?;
            repository.choose_branch(&choice.branch, choice.base_branch.as_deref());
        }
        Ok(())
    }

    /// Algum repositório ainda sem a cópia aberta.
    pub fn has_pending_copies(&self) -> bool {
        self.repositories.iter().any(|repository| repository.copy_state == WorkCopyState::Pending)
    }

    /// Repositórios com a cópia aberta, na ordem do plano.
    pub fn open_copies(&self) -> impl Iterator<Item = &RunRepository> {
        self.repositories.iter().filter(|repository| repository.copy_state == WorkCopyState::Open && repository.work_copy.is_some())
    }

    fn set_status(&mut self, status: RunStatus) {
        self.status = status;
        self.updated_at = Utc::now();
    }

    /// Próximo agente; `None` = todos já atuaram.
    /// Quem atua agora: quem o usuário escolheu para resolver o bloqueio em análise, senão o da vez.
    pub fn current_agent_id(&self) -> Option<&str> {
        match (&self.chosen_resolver_id, self.has_open_blocker) {
            (Some(resolver), true) => Some(resolver.as_str()),
            _ => self.agent_ids.get(self.next_index).map(String::as_str),
        }
    }

    /// Quem resolve o bloqueio em análise: o escolhido pelo usuário, senão o da fila.
    pub fn resolver_of_open_blocker(&self) -> Option<&str> {
        self.chosen_resolver_id.as_deref().or(self.blocker_resolver_id.as_deref())
    }

    /// O agente atual concluiu sem pedir volta: segue para o próximo.
    pub fn advance(&mut self) {
        self.next_index += 1;
        self.updated_at = Utc::now();
    }

    /// Plano pronto: a execução para até o usuário aprovar ou pedir ajuste.
    pub fn wait_for_plan_approval(&mut self) {
        self.advance();
        self.set_status(RunStatus::AwaitingPlanApproval);
    }

    /// Aprovado pelo usuário: segue do agente depois do Planejador.
    pub fn approve_plan(&mut self) -> Result<(), String> {
        if self.status != RunStatus::AwaitingPlanApproval {
            return Err(no_plan_awaiting().into());
        }
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// Plano descartado pelo usuário: a execução termina cancelada, sem a fila seguir.
    pub fn discard_plan(&mut self) -> Result<(), String> {
        if self.status != RunStatus::AwaitingPlanApproval {
            return Err(no_plan_awaiting().into());
        }
        self.set_status(RunStatus::Cancelled);
        Ok(())
    }

    /// Ajuste pedido pelo usuário enquanto o plano espera aprovação: o Planejador refaz.
    pub fn replan(&mut self, planner_index: usize) {
        self.next_index = planner_index;
        self.set_status(RunStatus::Running);
    }

    /// O agente da vez terminou e a fila pede ao usuário a aprovação do resultado (a mensagem `message_id`): a vez fica nele.
    pub fn wait_for_step_approval(&mut self, agent_id: &str, message_id: &str) {
        self.awaiting_step = Some(AwaitingStep { agent_id: agent_id.to_string(), message_id: message_id.to_string() });
        self.set_status(RunStatus::AwaitingStepApproval);
    }

    /// Resultado aprovado pelo usuário: segue do agente seguinte. Recusa se o resultado (`message_id`) não for o que espera.
    pub fn approve_step(&mut self, message_id: &str) -> Result<(), String> {
        let awaiting = self.awaiting_step.as_ref().filter(|_| self.status == RunStatus::AwaitingStepApproval);
        let awaiting = awaiting.ok_or_else(|| no_step_awaiting().to_string())?;
        if awaiting.message_id != message_id {
            return Err(stale_step_result().into());
        }
        self.awaiting_step = None;
        self.next_index += 1;
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// Ajuste pedido pelo usuário (uma mensagem, ou a resposta às perguntas do agente): o agente da vez refaz o resultado.
    pub fn adjust_step(&mut self) -> Result<(), String> {
        if self.status != RunStatus::AwaitingStepApproval {
            return Err(no_step_awaiting().into());
        }
        self.awaiting_step = None;
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// O usuário encerra a execução parada à espera da aprovação de um resultado.
    pub fn discard_step(&mut self) -> Result<(), String> {
        if self.status != RunStatus::AwaitingStepApproval {
            return Err(no_step_awaiting().into());
        }
        self.awaiting_step = None;
        self.set_status(RunStatus::Cancelled);
        Ok(())
    }

    /// Parada esperando o usuário (aprovar o plano ou um resultado, responder ao bloqueio ou decidir quem refaz): as cópias
    /// isoladas continuam abertas.
    pub fn is_waiting_for_user(&self) -> bool {
        matches!(
            self.status,
            RunStatus::AwaitingPlanApproval | RunStatus::AwaitingBlockerAnswer | RunStatus::AwaitingStepApproval | RunStatus::AwaitingRecovery
        )
    }

    /// Parada sem esperar o usuário (terminou, foi reprovada, cancelada, bloqueada ou falhou): uma mensagem pode ir a um
    /// agente dela (`redirect_to`).
    pub fn is_stopped(&self) -> bool {
        self.status != RunStatus::Running && !self.is_waiting_for_user()
    }

    /// Em que pé a execução está, no painel Acompanhar execuções: andando; esperando o usuário (aprovar o plano, responder
    /// ao bloqueio ou publicar o trabalho aprovado); concluída (inclusive sem nada a publicar); ou parada sem sucesso
    /// (reprovada, bloqueada, cancelada ou com falha, publicação falha inclusive).
    pub fn activity(&self) -> RunActivity {
        if self.status == RunStatus::Running {
            return RunActivity::Running;
        }
        let awaits_publication = self.kind == RunKind::Task && self.can_deliver();
        if self.is_waiting_for_user() || awaits_publication {
            return RunActivity::WaitingForUser;
        }
        match self.status {
            RunStatus::Approved | RunStatus::Completed | RunStatus::Delivered => RunActivity::Done,
            _ => RunActivity::Stopped,
        }
    }

    /// A fila já deu as voltas seguidas que pode dar sem o usuário: a próxima espera ele decidir.
    pub fn needs_the_user_to_return(&self) -> bool {
        self.unattended_returns >= self.flow.max_unattended_returns
    }

    /// O usuário participou (decidiu, aprovou ou escreveu): as voltas seguidas contam de novo.
    pub fn attended_by_user(&mut self) {
        self.unattended_returns = 0;
    }

    /// O trabalho reprovado volta para a posição `index` (o Desenvolvedor, o Planejador...) e a fila segue dali.
    pub fn send_back_to(&mut self, index: usize) {
        self.developer_returns = self.developer_returns.saturating_add(1);
        self.unattended_returns = self.unattended_returns.saturating_add(1);
        self.next_index = index;
        self.updated_at = Utc::now();
    }

    /// O bloqueio vai a `resolver_id` (que pode não ser quem costuma resolver). Resolvido, o Desenvolvedor retoma
    /// (`resume_after_blocker`).
    pub fn send_blocker_to(&mut self, resolver_id: &str) {
        self.blocker_returns = self.blocker_returns.saturating_add(1);
        self.unattended_returns = self.unattended_returns.saturating_add(1);
        self.has_open_blocker = true;
        // Quem costuma resolver atua na posição dele (a vez passa a ele); outro agente entra no lugar dele só neste bloqueio.
        let position = self.agent_ids.iter().position(|id| id == resolver_id);
        match position.filter(|_| self.blocker_resolver_id.as_deref() == Some(resolver_id)) {
            Some(index) => {
                self.chosen_resolver_id = None;
                self.orchestrator_chose_resolver = false;
                self.next_index = index;
            }
            None => {
                self.chosen_resolver_id = Some(resolver_id.to_string());
                self.orchestrator_chose_resolver = true;
            }
        }
        self.updated_at = Utc::now();
    }

    /// A fila para e espera o usuário decidir quem refaz; a vez fica em quem reprovou ou bloqueou.
    pub fn wait_for_recovery(&mut self, pending: PendingRecovery) {
        self.pending_recovery = Some(pending);
        self.set_status(RunStatus::AwaitingRecovery);
    }

    /// O usuário decidiu no cartão (ou escreveu a quem refaz): o problema sai da espera e a execução volta a andar. Quem
    /// chama manda o trabalho com `send_back_to` ou `send_blocker_to`.
    pub fn take_pending_recovery(&mut self) -> Result<PendingRecovery, String> {
        let pending = self.pending_recovery.take().filter(|_| self.status == RunStatus::AwaitingRecovery);
        let pending = pending.ok_or_else(|| no_recovery_awaiting().to_string())?;
        self.set_status(RunStatus::Running);
        Ok(pending)
    }

    /// O usuário encerrou no cartão: a execução termina reprovada ou bloqueada, e uma mensagem
    /// ainda continua dali.
    pub fn end_recovery(&mut self) -> Result<(), String> {
        let pending = self.take_pending_recovery()?;
        self.set_status(match pending.trouble {
            Trouble::Rejected => RunStatus::Rejected,
            Trouble::Blocked => RunStatus::Blocked,
        });
        Ok(())
    }

    /// Quem resolve precisa do usuário: a execução espera a resposta no chat (quem resolve atua de novo com ela).
    pub fn wait_for_blocker_answer(&mut self) {
        self.set_status(RunStatus::AwaitingBlockerAnswer);
    }

    /// Resposta do usuário ao bloqueio: quem resolve volta a atuar, já com a resposta na conversa.
    pub fn answer_blocker(&mut self) -> Result<(), String> {
        if self.status != RunStatus::AwaitingBlockerAnswer {
            return Err(no_blocker_awaiting().into());
        }
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// Bloqueio resolvido: o Desenvolvedor retoma a implementação (sem Desenvolvedor na fila, a execução para bloqueada).
    pub fn resume_after_blocker(&mut self, developer_index: Option<usize>) {
        self.has_open_blocker = false;
        self.chosen_resolver_id = None;
        self.orchestrator_chose_resolver = false;
        match developer_index {
            Some(index) => {
                self.next_index = index;
                self.updated_at = Utc::now();
            }
            None => self.set_status(RunStatus::Blocked),
        }
    }

    /// O usuário encerra a execução parada à espera da resposta sobre o bloqueio.
    pub fn dismiss_blocker(&mut self) -> Result<(), String> {
        if self.status != RunStatus::AwaitingBlockerAnswer {
            return Err(no_blocker_awaiting().into());
        }
        self.has_open_blocker = false;
        self.chosen_resolver_id = None;
        self.set_status(RunStatus::Cancelled);
        Ok(())
    }

    /// Pedido parado num bloqueio do Desenvolvedor: `resolver_id` (escolhido pelo usuário) resolve o bloqueio com a mensagem
    /// e, resolvido, o Desenvolvedor retoma. Na fila do pedido (`index`), a vez passa a ele; fora dela, ele atua sem tirar a
    /// vez do Desenvolvedor. Não conta como volta: a escolha é do usuário.
    pub fn resolve_blocker_with(&mut self, resolver_id: &str, index: Option<usize>) -> Result<(), String> {
        if self.kind != RunKind::Task || self.status != RunStatus::Blocked {
            return Err(no_developer_blocker().into());
        }
        self.chosen_resolver_id = Some(resolver_id.to_string());
        self.orchestrator_chose_resolver = false;
        self.has_open_blocker = true;
        self.return_point = None;
        self.reopen_copies();
        if let Some(index) = index {
            self.next_index = index;
        }
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// Quem o usuário escolheu para resolver o bloqueio saiu (foi excluído): o pedido volta a parar no bloqueio, à espera de
    /// outra escolha.
    pub fn drop_chosen_resolver(&mut self) {
        self.has_open_blocker = false;
        self.chosen_resolver_id = None;
        self.set_status(RunStatus::Blocked);
    }

    /// Quem o usuário escolheu para resolver o bloqueio falhou: ele tenta de novo ("Continuar"), com o bloqueio ainda aberto.
    pub fn retry_chosen_resolution(&mut self) -> Result<(), String> {
        if self.status != RunStatus::Failed || !self.has_open_blocker || self.chosen_resolver_id.is_none() {
            return Err(run_not_stopped().into());
        }
        self.reopen_copies();
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// As cópias fecharam quando a execução parou: reabrem antes do agente (a mantida, com as alterações, é reaproveitada).
    fn reopen_copies(&mut self) {
        for repository in &mut self.repositories {
            if matches!(repository.copy_state, WorkCopyState::Removed | WorkCopyState::KeptWithChanges) {
                *repository = repository.continued();
            }
        }
    }

    /// Todos atuaram: aprovada se a fila tinha verificação (Testador ou Revisor), senão só concluída; a entrega, entregue.
    pub fn complete(&mut self, had_verification: bool) {
        let status = match self.kind {
            RunKind::Delivery => RunStatus::Delivered,
            RunKind::Task if had_verification => RunStatus::Approved,
            RunKind::Task => RunStatus::Completed,
        };
        self.set_status(status);
    }

    /// A execução parada continua no agente da posição `index` (o que falhou, de novo, ou o que o usuário escolheu), com o
    /// contexto que ela já tem. Seguindo a fila, os seguintes atuam depois dele; com volta, só ele atua e a execução volta a
    /// onde estava (`return_from_recipient`). Quais posições cabem é decidido por quem chama (`can_receive`).
    pub fn redirect_to(&mut self, index: usize, after: AfterRecipient) -> Result<(), String> {
        if !self.is_stopped() {
            return Err(run_not_stopped().into());
        }
        let agent_id = self.agent_ids.get(index).ok_or_else(|| agent_not_in_run().to_string())?;
        let was_failed = self.status == RunStatus::Failed;
        // O bloqueio em análise só continua numa falha, se quem retoma é quem o resolve.
        self.has_open_blocker = was_failed && self.has_open_blocker && self.resolver_of_open_blocker() == Some(agent_id.as_str());
        if !self.has_open_blocker {
            self.chosen_resolver_id = None;
        }
        match after {
            // Numa falha durante uma volta, o ponto continua o de antes dela.
            AfterRecipient::ReturnToPrevious => {
                self.return_point = self.return_point.or(Some(ReturnPoint { next_index: self.next_index, status: self.status }));
            }
            // Quem chama manda a resolução para `resolve_blocker_with`.
            AfterRecipient::FollowQueue | AfterRecipient::ResolveBlocker => {
                self.return_point = None;
                // Um pedido novo depois do fim: as voltas ao Desenvolvedor e os bloqueios contam de novo.
                if !was_failed {
                    self.developer_returns = 0;
                    self.blocker_returns = 0;
                }
            }
        }
        self.reopen_copies();
        self.next_index = index;
        self.set_status(RunStatus::Running);
        Ok(())
    }

    /// O agente da mensagem com volta terminou (ou foi parado): a execução volta a onde estava, sem os seguintes atuarem.
    /// Devolve se havia para onde voltar.
    pub fn return_from_recipient(&mut self) -> bool {
        let Some(point) = self.return_point.take() else { return false };
        self.next_index = point.next_index;
        self.set_status(point.status);
        true
    }

    pub fn cancel(&mut self) {
        self.awaiting_step = None;
        self.pending_recovery = None;
        self.set_status(RunStatus::Cancelled);
    }

    pub fn fail(&mut self) {
        self.awaiting_step = None;
        self.pending_recovery = None;
        self.set_status(RunStatus::Failed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scoped_request_takes_only_its_slice_and_the_planner_goes_first_when_there_is_nowhere_to_work() {
        use crate::adapters::outbound::seed::default_agents;
        let request: Vec<AgentProfile> = default_agents().into_iter().filter(|a| a.id != "publisher" && a.id != "assistant").collect();
        let scope = |agent_id: &str, reach| RequestScope { agent_id: agent_id.into(), reach, follow_to_end: false };
        let slice = |scope: RequestScope, has_repositories| scope.agents_of(&request, has_repositories);

        for agent in &request {
            assert_eq!(slice(scope(&agent.id, RequestReach::OnlyAgent), false).unwrap(), [agent.id.as_str()]);
        }
        assert_eq!(slice(scope("tester", RequestReach::OnlyAgent), true).unwrap(), ["tester"]);
        assert_eq!(slice(scope("planner", RequestReach::OnlyAgent), false).unwrap(), ["planner"]);
        assert_eq!(slice(scope("developer", RequestReach::UpToAgent), false).unwrap(), ["planner", "developer"]);
        assert_eq!(slice(scope("reviewer", RequestReach::UpToAgent), true).unwrap(), ["planner", "developer", "tester", "reviewer"]);
        assert_eq!(slice(scope("developer", RequestReach::FromAgent), true).unwrap(), ["developer", "tester", "reviewer"]);
        assert_eq!(slice(scope("tester", RequestReach::FromAgent), false).unwrap(), ["planner", "tester", "reviewer"]);
        // Um pedido isolado também funciona em uma fila sem Planejador.
        assert!(slice(scope("publisher", RequestReach::OnlyAgent), true).is_err());
        let without_planner: Vec<AgentProfile> = request.iter().filter(|a| a.id != "planner").cloned().collect();
        assert_eq!(scope("developer", RequestReach::OnlyAgent).agents_of(&without_planner, false).unwrap(), ["developer"]);
        assert_eq!(scope("developer", RequestReach::OnlyAgent).agents_of(&without_planner, true).unwrap(), ["developer"]);
    }

    #[test]
    fn the_chosen_resolver_acts_outside_the_request_and_hands_back_to_the_developer() {
        let mut blocked = run();
        blocked.status = RunStatus::Blocked;
        blocked.next_index = 1;
        let mut running = blocked.clone();
        running.status = RunStatus::Running;
        assert!(running.resolve_blocker_with("publisher", None).is_err(), "só com o pedido parado no bloqueio");

        let mut run = blocked.clone();
        run.resolve_blocker_with("publisher", None).unwrap();
        assert_eq!((run.status, run.current_agent_id(), run.next_index), (RunStatus::Running, Some("publisher"), 1));
        assert_eq!(run.step_for("publisher", StepKind::Delivery), StepKind::BlockerResolution);
        run.fail();
        run.retry_chosen_resolution().unwrap();
        assert_eq!(run.current_agent_id(), Some("publisher"), "o Continuar tenta de novo com ele");
        run.resume_after_blocker(Some(1));
        let developer = Some(run.agent_ids[1].as_str());
        assert_eq!((run.current_agent_id(), run.chosen_resolver_id.as_deref(), run.has_open_blocker), (developer, None, false));

        // Na fila do pedido, a vez passa a ele; saindo da fila, o pedido volta a parar no bloqueio.
        let mut in_request = blocked.clone();
        let first = in_request.agent_ids[0].clone();
        in_request.resolve_blocker_with(&first, Some(0)).unwrap();
        assert_eq!(in_request.next_index, 0);
        in_request.drop_chosen_resolver();
        assert_eq!((in_request.status, in_request.has_open_blocker), (RunStatus::Blocked, false));
    }

    fn run() -> Run {
        Run::new(vec!["planner".into(), "developer".into(), "tester".into(), "reviewer".into()])
    }

    #[test]
    fn a_result_waits_on_its_agent_until_approved_adjusted_or_discarded() {
        let mut run = run();
        run.next_index = 1;
        run.wait_for_step_approval("developer", "m1");
        assert!(run.is_waiting_for_user() && !run.is_stopped());
        assert_eq!((run.status.key(), run.current_agent_id()), ("awaitingStepApproval", Some("developer")));

        let mut stale = run.clone();
        assert_eq!(stale.approve_step("m0").unwrap_err(), stale_step_result());
        assert_eq!(stale.status, RunStatus::AwaitingStepApproval, "aprovar um resultado antigo não mexe na execução");

        let mut approved = run.clone();
        approved.approve_step("m1").unwrap();
        assert_eq!((approved.status, approved.current_agent_id(), approved.awaiting_step.clone()), (RunStatus::Running, Some("tester"), None));
        assert_eq!(approved.approve_step("m1").unwrap_err(), no_step_awaiting(), "a mesma aprovação não vale duas vezes");

        let mut adjusted = run.clone();
        adjusted.adjust_step().unwrap();
        assert_eq!((adjusted.status, adjusted.current_agent_id()), (RunStatus::Running, Some("developer")), "o mesmo agente refaz");

        let mut discarded = run;
        discarded.discard_step().unwrap();
        assert_eq!((discarded.status, discarded.awaiting_step), (RunStatus::Cancelled, None));
    }

    #[test]
    fn the_result_line_is_read_in_any_language_and_its_absence_is_a_doubt() {
        assert_eq!(ResultSignal::parse("Feito.\n\n**RESULTADO: PRONTO**"), ResultSignal::Ready);
        assert_eq!(ResultSignal::parse("Done.\nRESULT: READY"), ResultSignal::Ready);
        assert_eq!(ResultSignal::parse("RESULTADO: PRONTO\nRESULTADO: DÚVIDAS"), ResultSignal::Doubts, "vale a última");
        assert_eq!(ResultSignal::parse("Sem a linha."), ResultSignal::Doubts);
        assert_eq!(ResultSignal::of_all([ResultSignal::Ready, ResultSignal::Doubts]), ResultSignal::Doubts);
        assert_eq!(ResultSignal::of_all([ResultSignal::Ready, ResultSignal::Ready]), ResultSignal::Ready);
    }

    #[test]
    fn a_new_run_keeps_the_flow_it_started_with() {
        let mut previous = run();
        previous.flow.step_policies.insert("developer".into(), crate::domain::queue::ResultApproval::Always);
        let continued = Run::continuing(vec!["developer".into()], Some(&previous));
        assert_eq!(continued.flow, previous.flow);
    }

    #[test]
    fn activity_puts_what_needs_the_user_apart_from_what_ended() {
        let with = |status: RunStatus, kind: RunKind, publishes: bool| {
            let mut run = run();
            run.status = status;
            run.kind = kind;
            run.publishes = publishes;
            run.repositories = vec![repository()];
            run.activity()
        };
        use RunActivity::*;
        assert_eq!(with(RunStatus::Running, RunKind::Task, true), Running);
        assert_eq!(with(RunStatus::AwaitingPlanApproval, RunKind::Task, true), WaitingForUser);
        assert_eq!(with(RunStatus::AwaitingBlockerAnswer, RunKind::Task, true), WaitingForUser);
        assert_eq!(with(RunStatus::AwaitingStepApproval, RunKind::Task, true), WaitingForUser);
        // Aprovada numa fila que publica: falta o usuário publicar. Sem o Publicador, terminou.
        assert_eq!(with(RunStatus::Approved, RunKind::Task, true), WaitingForUser);
        assert_eq!(with(RunStatus::Approved, RunKind::Task, false), Done);
        assert_eq!(with(RunStatus::Completed, RunKind::Task, false), Done);
        assert_eq!(with(RunStatus::Delivered, RunKind::Delivery, true), Done);
        // Publicação que falhou é parada, mesmo podendo ser repetida.
        assert_eq!(with(RunStatus::Failed, RunKind::Delivery, true), Stopped);
        for status in [RunStatus::Rejected, RunStatus::Failed, RunStatus::Cancelled, RunStatus::Blocked] {
            assert_eq!(with(status, RunKind::Task, true), Stopped, "{status:?}");
        }
    }

    #[test]
    fn reads_the_last_verdict_line_in_any_markdown_form() {
        assert_eq!(Verdict::parse("Tudo certo.\n\nVEREDITO: APROVADO"), Some(Verdict::Approved));
        assert_eq!(Verdict::parse("**Veredito: reprovado** - faltou o teste"), Some(Verdict::Rejected));
        assert_eq!(Verdict::parse("## `VEREDITO: REPROVADO`"), Some(Verdict::Rejected));
        // A última linha vale: o juiz mudou de ideia no debate.
        assert_eq!(Verdict::parse("VEREDITO: REPROVADO\n...depois de ler os outros...\nVEREDITO: APROVADO"), Some(Verdict::Approved));
        assert_eq!(Verdict::parse("Sem decisão aqui."), None);
        assert_eq!(Verdict::or_rejected(Verdict::parse("Sem decisão aqui.")), Verdict::Rejected);
    }

    #[test]
    fn panel_needs_a_majority_and_a_tie_rejects() {
        use Verdict::{Approved as A, Rejected as R};
        assert_eq!(Verdict::of_panel(&[A, A, R]), A);
        assert_eq!(Verdict::of_panel(&[A, R]), R);
        assert_eq!(Verdict::of_panel(&[A]), A);
        assert_eq!(Verdict::of_panel(&[R, R, A]), R);
    }

    #[test]
    fn stops_for_the_plan_and_continues_after_approval() {
        let mut run = run();
        assert_eq!(run.current_agent_id(), Some("planner"));
        run.wait_for_plan_approval();
        assert_eq!((run.status, run.current_agent_id()), (RunStatus::AwaitingPlanApproval, Some("developer")));
        run.replan(0);
        assert_eq!((run.status, run.current_agent_id()), (RunStatus::Running, Some("planner")));
        run.wait_for_plan_approval();
        run.approve_plan().unwrap();
        assert_eq!((run.status, run.current_agent_id()), (RunStatus::Running, Some("developer")));
        assert!(run.approve_plan().is_err(), "não há mais plano esperando");
    }

    #[test]
    fn returns_in_a_row_need_the_user_until_they_take_part() {
        let mut run = run();
        run.blocker_resolver_id = Some("planner".into());
        run.send_back_to(1);
        assert_eq!((run.current_agent_id(), run.developer_returns), (Some("developer"), 1));
        run.send_blocker_to("planner");
        assert!(!run.needs_the_user_to_return(), "duas voltas");
        run.send_back_to(0);
        assert!(run.needs_the_user_to_return(), "reprovações e bloqueios contam juntos");
        run.attended_by_user();
        assert!(!run.needs_the_user_to_return());
        assert_eq!((run.developer_returns, run.blocker_returns), (2, 1), "o total da execução continua");
        // O limite é o da fila.
        run.flow.max_unattended_returns = 1;
        run.send_back_to(1);
        assert!(run.needs_the_user_to_return());
    }

    #[test]
    fn completion_depends_on_having_verification() {
        let mut run = run();
        run.complete(true);
        assert_eq!(run.status, RunStatus::Approved);
        run.complete(false);
        assert_eq!(run.status, RunStatus::Completed);
    }

    #[test]
    fn keys_round_trip() {
        for status in RunStatus::ALL {
            assert_eq!(RunStatus::from_key(status.key()), Some(status));
            assert_eq!(serde_json::to_value(status).unwrap(), status.key());
        }
        for step in StepKind::ALL {
            assert_eq!(StepKind::from_key(step.key()), Some(step));
            assert_eq!(serde_json::to_value(step).unwrap(), step.key());
        }
        assert_eq!(Verdict::from_key("rejected"), Some(Verdict::Rejected));
        for kind in [RunKind::Task, RunKind::Delivery] {
            assert_eq!(RunKind::from_key(kind.key()), Some(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.key());
        }
    }

    fn repository() -> RunRepository {
        RunRepository {
            code_host: crate::domain::setup::IntegrationKind::Gitlab,
            project: "grupo/app".into(),
            branch: "feature/CLOUD-1".into(),
            base_branch: None,
            local_path: Some("C:/git/app".into()),
            needs_clone: false,
            work_copy: Some("C:/git/.orquestra/app-1".into()),
            copy_state: WorkCopyState::KeptWithChanges,
        }
    }

    #[test]
    fn delivery_follows_an_approved_run_with_repositories() {
        let mut task = run();
        task.repositories = vec![repository()];
        assert!(!task.can_deliver(), "em andamento não entrega");
        task.complete(true);
        assert!(task.can_deliver());
        task.status = RunStatus::Rejected;
        assert!(!task.can_deliver(), "reprovada não entrega");
        task.status = RunStatus::Completed;
        assert!(task.can_deliver(), "fila sem verificação também entrega");
        let mut without_repositories = run();
        without_repositories.complete(true);
        assert!(!without_repositories.can_deliver());
        let mut without_publisher = task.clone();
        without_publisher.publishes = false;
        assert!(!without_publisher.can_deliver(), "fila sem o Publicador não publica");

        // A fila inteira segue na publicação, com a vez no Publicador (no fim).
        let mut delivery = Run::delivering("publisher".into(), vec![], &task);
        assert_eq!(delivery.kind, RunKind::Delivery);
        assert_eq!(delivery.agent_ids, ["planner", "developer", "tester", "reviewer", "publisher"]);
        assert_eq!(delivery.current_agent_id(), Some("publisher"));
        assert_eq!(delivery.repositories[0].copy_state, WorkCopyState::Pending, "reabre a cópia mantida");
        assert_eq!(delivery.step_for("publisher", StepKind::Delivery), StepKind::Delivery);
        assert!(!delivery.can_deliver());
        delivery.fail();
        assert!(delivery.can_deliver(), "entrega que falhou pode ser repetida");
        let retry = Run::delivering("publisher".into(), vec![], &delivery);
        assert_eq!(retry.agent_ids.len(), 5, "na nova tentativa o Publicador não entra duas vezes");
        assert_eq!(retry.current_agent_id(), Some("publisher"));
        delivery.complete(true);
        assert_eq!(delivery.status, RunStatus::Delivered);
        assert!(!delivery.can_deliver());
        assert_eq!(task.step_for("tester", StepKind::Test), StepKind::Test);
    }

    #[test]
    fn a_failed_run_resumes_from_the_chosen_agent() {
        let mut failed = run();
        failed.advance();
        assert_eq!(failed.redirect_to(1, AfterRecipient::FollowQueue), Err(run_not_stopped().into()), "em andamento, não muda de agente");
        failed.fail();
        assert!(failed.redirect_to(9, AfterRecipient::FollowQueue).is_err());
        failed.redirect_to(1, AfterRecipient::FollowQueue).unwrap();
        assert_eq!((failed.status, failed.current_agent_id()), (RunStatus::Running, Some("developer")));
        failed.blocker_resolver_id = Some("planner".into());
        failed.has_open_blocker = true;
        failed.fail();
        failed.redirect_to(2, AfterRecipient::FollowQueue).unwrap();
        assert!(!failed.has_open_blocker, "retomar em outro agente deixa o bloqueio de lado");
    }

    #[test]
    fn a_message_to_an_agent_follows_the_queue_or_returns_to_where_the_run_was() {
        let mut finished = run();
        finished.repositories = vec![RunRepository { copy_state: WorkCopyState::Removed, ..repository() }];
        finished.next_index = 4;
        finished.developer_returns = 2;
        finished.complete(true);

        let mut follow = finished.clone();
        follow.redirect_to(1, AfterRecipient::FollowQueue).unwrap();
        assert_eq!((follow.status, follow.current_agent_id(), follow.return_point), (RunStatus::Running, Some("developer"), None));
        assert_eq!(follow.developer_returns, 0, "um pedido novo conta as voltas de novo");
        assert_eq!(follow.repositories[0].copy_state, WorkCopyState::Pending, "a cópia reabre antes do agente");
        assert!(!follow.return_from_recipient(), "seguindo a fila, não há volta");

        let mut detour = finished.clone();
        detour.redirect_to(1, AfterRecipient::ReturnToPrevious).unwrap();
        assert_eq!(detour.return_point, Some(ReturnPoint { next_index: 4, status: RunStatus::Approved }));
        detour.fail();
        detour.redirect_to(1, AfterRecipient::ReturnToPrevious).unwrap();
        assert_eq!(detour.return_point.map(|point| point.status), Some(RunStatus::Approved), "depois da falha, volta ao de antes");
        assert!(detour.return_from_recipient());
        assert_eq!((detour.status, detour.next_index, detour.return_point), (RunStatus::Approved, 4, None));

        let mut waiting = run();
        waiting.wait_for_plan_approval();
        assert_eq!(waiting.redirect_to(0, AfterRecipient::ReturnToPrevious), Err(run_not_stopped().into()));
    }

    #[test]
    fn agents_after_the_publisher_act_only_once_the_publication_is_confirmed() {
        let mut task = run();
        task.repositories = vec![repository()];
        task.complete(true);
        let mut delivery = Run::delivering("publisher".into(), vec!["summarizer".into()], &task);
        assert_eq!(delivery.agent_ids, ["planner", "developer", "tester", "reviewer", "publisher", "summarizer"]);
        assert_eq!(delivery.step_for("summarizer", StepKind::Contribution), StepKind::Delivery, "antes da confirmação, ainda é a publicação");

        delivery.confirm_publication();
        assert!(delivery.is_published);
        assert_eq!(delivery.current_agent_id(), Some("summarizer"));
        assert_eq!(delivery.step_for("summarizer", StepKind::Contribution), StepKind::Contribution);
        // Falhou depois de publicar: publicar de novo duplicaria o MR e o comentário.
        delivery.fail();
        assert!(!delivery.can_deliver());

        // Uma nova tentativa (publicação que falhou antes da confirmação) não duplica o Publicador nem quem vem depois.
        let mut failed = Run::delivering("publisher".into(), vec!["summarizer".into()], &task);
        failed.fail();
        let retry = Run::delivering("publisher".into(), vec!["summarizer".into()], &failed);
        assert_eq!(retry.agent_ids, ["planner", "developer", "tester", "reviewer", "publisher", "summarizer"]);
        assert_eq!(retry.current_agent_id(), Some("publisher"));
    }

    #[test]
    fn a_request_stopped_before_changes_keeps_the_previous_publication_reachable() {
        let mut task = run();
        task.repositories = vec![repository()];
        task.complete(true);
        let mut delivery = Run::delivering("publisher".into(), vec!["summarizer".into()], &task);
        delivery.confirm_publication();
        let agents = ["planner", "developer", "tester", "reviewer"].map(String::from).to_vec();

        // Pedido novo interrompido no plano, e outro depois dele: os dois guardam a mesma publicação.
        let mut interrupted = Run::continuing(agents.clone(), Some(&delivery));
        let publication = interrupted.previous_publication.clone().expect("guarda a publicação confirmada");
        assert_eq!((publication.run_id.as_str(), publication.agent_ids.len()), (delivery.id.as_str(), 6));
        interrupted.cancel();
        assert!(interrupted.stopped_before_changes());
        let mut again = Run::continuing(agents.clone(), Some(&interrupted));
        assert_eq!(again.previous_publication, Some(publication.clone()));

        // Com as cópias abertas, o pedido mudou algo: o próximo não alcança mais a publicação.
        again.repositories[0].copy_state = WorkCopyState::Open;
        again.fail();
        assert!(!again.stopped_before_changes());
        assert_eq!(Run::continuing(agents.clone(), Some(&again)).previous_publication, None);
        // Nem um pedido aprovado (ele vai para a própria publicação).
        assert_eq!(Run::delivering("publisher".into(), vec![], &task).previous_publication, None);

        // Agentes depois do Publicador trocados pelos da fila de hoje: o ponto do fim segue no fim.
        let mut followed = delivery.clone();
        followed.follow_after_publication(4, vec![]);
        assert_eq!((followed.agent_ids.len(), followed.next_index), (5, 5));
        followed.follow_after_publication(4, vec!["helper".into(), "summarizer".into()]);
        assert_eq!((followed.agent_ids.last().map(String::as_str), followed.next_index), (Some("summarizer"), 7));

        let reopened = delivery.reopened();
        assert_ne!(reopened.id, delivery.id);
        assert!(reopened.is_published && reopened.kind == RunKind::Delivery && reopened.status == delivery.status);
        assert!(reopened.repositories.iter().all(|repository| repository.copy_state == WorkCopyState::Pending));
    }

    #[test]
    fn reads_the_blocker_line_by_step() {
        let found = "Falta a tabela de fornecedores no banco.\n\n**BLOQUEIO: ENCONTRADO**";
        assert_eq!(BlockerSignal::of_step(StepKind::Implementation, found), Some(BlockerSignal::Found));
        assert_eq!(BlockerSignal::of_step(StepKind::Implementation, "Pronto, implementado."), None, "sem a linha, concluiu");
        assert_eq!(BlockerSignal::of_step(StepKind::Implementation, "BLOQUEIO: RESOLVIDO"), None, "o Desenvolvedor só avisa");
        assert_eq!(BlockerSignal::of_step(StepKind::BlockerResolution, "Use a view.\nBLOQUEIO: RESOLVIDO"), Some(BlockerSignal::Resolved));
        assert_eq!(BlockerSignal::of_step(StepKind::BlockerResolution, "1. Qual tabela?\nBloqueio: perguntar"), Some(BlockerSignal::AskUser));
        assert_eq!(BlockerSignal::of_step(StepKind::BlockerResolution, "Não sei."), Some(BlockerSignal::AskUser), "sem decidir, pergunta");
        assert_eq!(BlockerSignal::of_step(StepKind::Test, found), None);
    }

    #[test]
    fn reads_the_plan_line_and_counts_a_missing_one_as_doubts() {
        assert_eq!(PlanSignal::parse("1. Criar a coluna.\n\n**PLANO: PRONTO**"), PlanSignal::Ready);
        assert_eq!(PlanSignal::parse("Qual tabela?\nPlano: dúvidas"), PlanSignal::Doubts);
        assert_eq!(PlanSignal::parse("PLANO: PRONTO\nDepois pensei melhor.\nPLANO: DÚVIDAS"), PlanSignal::Doubts, "vale a última");
        assert_eq!(PlanSignal::parse("1. Criar a coluna."), PlanSignal::Doubts, "sem a linha, o usuário decide");
    }

    #[test]
    fn markers_are_read_in_both_languages_whatever_the_language_in_use() {
        use crate::domain::locale::with_locale;
        for locale in [Locale::PtBr, Locale::En] {
            with_locale(locale, || {
                assert_eq!(Verdict::parse("All good.\n\n**VERDICT: APPROVED**"), Some(Verdict::Approved));
                assert_eq!(Verdict::parse("## `Verdict: rejected` - missing test"), Some(Verdict::Rejected));
                assert_eq!(Verdict::parse("Tudo certo.\nVEREDITO: APROVADO"), Some(Verdict::Approved));
                // A última linha vale, mesmo trocando de idioma no meio.
                assert_eq!(Verdict::parse("VEREDITO: APROVADO\n...\nVERDICT: REJECTED"), Some(Verdict::Rejected));
                assert_eq!(Verdict::parse("No decision here."), None);

                assert_eq!(BlockerSignal::of_step(StepKind::Implementation, "Missing table.\nBLOCKER: FOUND"), Some(BlockerSignal::Found));
                assert_eq!(BlockerSignal::of_step(StepKind::Implementation, "BLOQUEIO: ENCONTRADO"), Some(BlockerSignal::Found));
                assert_eq!(BlockerSignal::of_step(StepKind::BlockerResolution, "Use the view.\n**Blocker: resolved**"), Some(BlockerSignal::Resolved));
                assert_eq!(BlockerSignal::parse("1. Which table?\nBLOCKER: ASK"), Some(BlockerSignal::AskUser));

                assert_eq!(PlanSignal::parse("1. Add the column.\n\n**PLAN: READY**"), PlanSignal::Ready);
                assert_eq!(PlanSignal::parse("Which table?\nPlan: questions"), PlanSignal::Doubts);
                assert_eq!(PlanSignal::parse("PLANO: PRONTO"), PlanSignal::Ready);
            });
        }
    }

    #[test]
    fn instructions_ask_for_the_markers_of_the_language_in_use() {
        use crate::domain::locale::with_locale;
        assert_eq!((verdict_marker().prefix, blocker_marker().ask, plan_marker().doubts), ("VEREDITO:", "PERGUNTAR", "DÚVIDAS"));
        with_locale(Locale::En, || {
            assert_eq!((verdict_marker().prefix, verdict_marker().approved), ("VERDICT:", "APPROVED"));
            assert_eq!((blocker_marker().prefix, blocker_marker().resolved), ("BLOCKER:", "RESOLVED"));
            assert_eq!((plan_marker().prefix, plan_marker().ready), ("PLAN:", "READY"));
            assert_eq!(no_plan_awaiting(), "There is no plan awaiting approval in this conversation.");
            assert_eq!(StepKind::Verdict.label(), "panel verdict");
        });
    }

    #[test]
    fn a_blocker_goes_to_the_resolver_and_back_to_the_developer() {
        let mut run = run();
        run.blocker_resolver_id = Some("planner".into());
        run.next_index = 1;
        run.send_blocker_to("planner");
        assert_eq!((run.current_agent_id(), run.blocker_returns), (Some("planner"), 1));
        assert_eq!(run.step_for("planner", StepKind::Plan), StepKind::BlockerResolution);
        assert_eq!(run.step_for("developer", StepKind::Implementation), StepKind::Implementation);

        run.wait_for_blocker_answer();
        assert_eq!(run.status, RunStatus::AwaitingBlockerAnswer);
        run.answer_blocker().unwrap();
        assert_eq!((run.status, run.current_agent_id()), (RunStatus::Running, Some("planner")));
        run.resume_after_blocker(Some(1));
        assert_eq!((run.current_agent_id(), run.has_open_blocker), (Some("developer"), false));
        assert_eq!(run.step_for("planner", StepKind::Plan), StepKind::Plan);
        assert_eq!(run.developer_returns, 0, "bloqueio não gasta as voltas");

        // Outro agente resolve no lugar de quem costuma, e o Desenvolvedor retoma.
        run.send_blocker_to("tester");
        assert_eq!((run.current_agent_id(), run.resolver_of_open_blocker()), (Some("tester"), Some("tester")));
        run.resume_after_blocker(Some(1));
        assert_eq!((run.current_agent_id(), run.blocker_returns), (Some("developer"), 2));
    }

    #[test]
    fn waiting_blocker_can_be_dismissed_only_while_waiting() {
        let mut run = run();
        run.blocker_resolver_id = Some("planner".into());
        assert!(run.dismiss_blocker().is_err());
        assert!(run.answer_blocker().is_err());
        run.send_blocker_to("planner");
        run.wait_for_blocker_answer();
        run.dismiss_blocker().unwrap();
        assert_eq!((run.status, run.has_open_blocker), (RunStatus::Cancelled, false));
    }
}
