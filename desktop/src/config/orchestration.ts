import type { MantineColor } from '@mantine/core';

import type { AfterRecipient, AgentProfile, Run, RunActivity, RunStatus, StepKind, Verdict, WorkCopyState } from '../core/types';
import { messages } from '../i18n';
import type { RunAgentState } from '../utils/runProgress';

/** Nome de cada etapa na tela (o núcleo usa os mesmos nomes no histórico que os agentes leem). */
export const stepLabel = (step: StepKind) => messages().runs.steps[step];

/** Etapas de juiz: o nome do modelo identifica quem votou. */
export const isJudgeStep = (step: StepKind | null | undefined) => step === 'judgeReview' || step === 'judgeDebate';

export const verdictLabel = (verdict: Verdict) => messages().runs.verdicts[verdict];
export const VERDICT_COLOR: Record<Verdict, MantineColor> = { approved: 'green', rejected: 'red' };

/** Cor da situação da execução (o texto vem de `runStatusLabel`). */
export const RUN_STATUS_COLOR: Record<RunStatus, MantineColor> = {
  running: 'blue',
  awaitingPlanApproval: 'yellow',
  approved: 'green',
  rejected: 'red',
  completed: 'gray',
  cancelled: 'gray',
  failed: 'red',
  delivered: 'teal',
  awaitingBlockerAnswer: 'yellow',
  blocked: 'orange',
  awaitingStepApproval: 'yellow',
  awaitingRecovery: 'yellow',
};

/** Situação da execução em texto curto. */
export const runStatusLabel = (status: RunStatus) => messages().runs.status[status];

/** Estados em que a execução para e espera o usuário. Mesma regra de `Run::is_waiting_for_user` no núcleo. */
const WAITING_STATUSES: RunStatus[] = ['awaitingPlanApproval', 'awaitingBlockerAnswer', 'awaitingStepApproval', 'awaitingRecovery'];

/** Parada esperando o usuário (aprovar o plano ou um resultado, responder ao bloqueio ou decidir quem refaz): a mensagem
 * continua a mesma execução, com os agentes dela. */
export const isWaitingForUser = (run: Run | null | undefined) => run !== null && run !== undefined && WAITING_STATUSES.includes(run.status);

/**
 * Cabe publicar (commit, push, MR e comentário no YouTrack): depois de uma execução aprovada (ou concluída, sem verificação)
 * de uma fila com o Publicador e com repositórios, e de novo depois de uma publicação que falhou ou foi cancelada. Mesma regra de `Run::can_deliver` no núcleo, que recusa o resto.
 */
export const canDeliver = (run: Run) => {
  const isFinished =
    run.kind === 'delivery'
      ? (run.status === 'failed' || run.status === 'cancelled') && !run.isPublished
      : run.status === 'approved' || run.status === 'completed';
  return isFinished && run.publishes && run.repositories.length > 0;
};

/**
 * Todos os agentes atuaram com sucesso: a publicação feita (com quem vem depois do Publicador) ou a tarefa terminada sem
 * nada a publicar. Uma tarefa aprovada com repositórios ainda espera o Publicador.
 */
export const isFullyDone = (run: Run) =>
  run.kind === 'delivery' ? run.status === 'delivered' : (run.status === 'approved' || run.status === 'completed') && !canDeliver(run);

/** Parada sem esperar o usuário (terminou, foi reprovada, cancelada ou falhou). Mesma regra de `Run::is_stopped` no núcleo. */
export const isStoppedRun = (run: Run) => run.status !== 'running' && !isWaitingForUser(run);

/**
 * Agentes que podem receber a mensagem com a execução parada. Mesma regra de `can_receive` no núcleo: no pedido, qualquer
 * um dela, seguindo a fila ou com volta, e, pronto para publicar (esperando o Publicar), também o Publicador, seguindo a
 * fila: a mensagem a ele é a publicação com o pedido dela; na publicação por confirmar, só o Publicador, seguindo a fila; confirmada, a
 * publicação não é refeita: o Publicador só recebe com volta (ex.: tratar as threads do MR), os demais nos dois modos. Um
 * pedido parado antes de mudar algo não esconde a publicação anterior (`previousPublicationAgentIds`). Na publicação
 * confirmada, depois do Publicador vêm os agentes da fila de hoje (`publicationAgentIds`: o Publicador e os seguintes nela).
 */
export function recipientAgentIds(run: Run, agents: AgentProfile[], after: AfterRecipient, publicationAgentIds: string[]): string[] {
  // Uma consulta concluída não deixa trabalho para retomar na próxima mensagem.
  if (!isStoppedRun(run) || (run.readOnly && isFullyDone(run))) return [];
  if (after === 'resolveBlocker') return blockerResolverCandidates(run, agents, publicationAgentIds);
  const isPublisher = (id: string) => agents.some((agent) => agent.id === id && agent.role === 'publisher');
  if (run.kind === 'task') {
    if (after === 'returnToPrevious' && run.publishes && run.repositories.length === 0 && isFullyDone(run)) {
      return [...run.agentIds, ...publicationAgentIds.filter(isPublisher)];
    }
    const publisherToDeliver = canDeliver(run) && after === 'followQueue' ? publicationAgentIds.filter(isPublisher) : [];
    return [...run.agentIds, ...previousPublicationAgentIds(run, isPublisher, after, publicationAgentIds), ...publisherToDeliver];
  }
  if (run.isPublished) {
    const agentIds = withCurrentPublication(run.agentIds, isPublisher, publicationAgentIds);
    return after === 'returnToPrevious' ? agentIds : agentIds.filter((id) => !isPublisher(id));
  }
  return after === 'followQueue' ? run.agentIds.filter(isPublisher) : [];
}

/**
 * Pedido parado num bloqueio do Desenvolvedor: quem o usuário pode escolher para resolver, qualquer agente da fila (os do
 * pedido, o Publicador e quem vem depois dele), menos o Desenvolvedor, que retoma depois. Mesma regra de
 * `blocker_resolution_run` no núcleo.
 */
function blockerResolverCandidates(run: Run, agents: AgentProfile[], publicationAgentIds: string[]): string[] {
  const isDeveloper = (id: string) => agents.some((agent) => agent.id === id && agent.role === 'developer');
  if (run.kind !== 'task' || run.status !== 'blocked' || !run.agentIds.some(isDeveloper)) return [];
  return [...new Set([...run.agentIds, ...publicationAgentIds])].filter((id) => !isDeveloper(id));
}

/** Quem atua agora: quem o usuário escolheu para resolver o bloqueio em análise, senão o da vez. Mesma regra de
 * `Run::current_agent_id` no núcleo. */
export const currentAgentId = (run: Run): string | undefined =>
  run.hasOpenBlocker && run.chosenResolverId ? run.chosenResolverId : run.agentIds[run.nextIndex];

/** Quem resolve o bloqueio em análise: o escolhido pelo usuário, senão o da fila. */
export const resolverOfOpenBlocker = (run: Run): string | null => run.chosenResolverId ?? run.blockerResolverId;

/**
 * Agentes da publicação confirmada com os que a fila tem hoje do Publicador em diante: um agente posto na fila depois de
 * publicar também recebe, e um excluído sai. Sem o Publicador na fila, fica como estava. Mesma regra de
 * `with_current_after_publication` no núcleo.
 */
function withCurrentPublication(agentIds: string[], isPublisher: (id: string) => boolean, publicationAgentIds: string[]): string[] {
  const publisherIndex = agentIds.findIndex(isPublisher);
  if (publisherIndex < 0 || publicationAgentIds.length === 0) return agentIds;
  return [...agentIds.slice(0, publisherIndex), ...publicationAgentIds];
}

/** Pedido interrompido ou que falhou antes de abrir as cópias: nenhum agente mudou o código. Mesma regra de `Run::stopped_before_changes`. */
const stoppedBeforeChanges = (run: Run) =>
  run.kind === 'task' &&
  (run.status === 'cancelled' || run.status === 'failed') &&
  run.repositories.every((r) => r.copyState === 'pending');

/**
 * Com o pedido parado antes de mudar algo, o Publicador e quem vem depois dele na publicação anterior ainda recebem, sobre
 * ela, como numa publicação confirmada: o Publicador só com volta. Mesma regra de `reopened_publication` no núcleo.
 */
function previousPublicationAgentIds(
  run: Run,
  isPublisher: (id: string) => boolean,
  after: AfterRecipient,
  publicationAgentIds: string[],
): string[] {
  const publication = run.previousPublication;
  if (!publication || !stoppedBeforeChanges(run)) return [];
  const agentIds = withCurrentPublication(publication.agentIds, isPublisher, publicationAgentIds);
  const publisherIndex = agentIds.findIndex(isPublisher);
  if (publisherIndex < 0) return [];
  const reachable = agentIds.slice(publisherIndex).filter((id) => !run.agentIds.includes(id));
  return after === 'returnToPrevious' ? reachable : reachable.filter((id) => !isPublisher(id));
}

/** Quem pode receber a mensagem e em que modos (`recipientAgentIds`), na ordem da execução. */
export interface MessageRecipient {
  agentId: string;
  modes: AfterRecipient[];
}

const AFTER_RECIPIENT_MODES: AfterRecipient[] = ['resolveBlocker', 'followQueue', 'returnToPrevious'];

export function messageRecipients(run: Run, agents: AgentProfile[], publicationAgentIds: string[]): MessageRecipient[] {
  const allowed = AFTER_RECIPIENT_MODES.map((mode) => ({ mode, agentIds: recipientAgentIds(run, agents, mode, publicationAgentIds) }));
  // Os da execução e, depois deles, os da publicação que ainda recebem, na ordem da fila de hoje.
  const ordered = [...new Set([...run.agentIds, ...publicationAgentIds, ...(run.previousPublication?.agentIds ?? [])])];
  return ordered.flatMap((agentId) => {
    const modes = allowed.filter(({ agentIds }) => agentIds.includes(agentId)).map(({ mode }) => mode);
    return modes.length > 0 ? [{ agentId, modes }] : [];
  });
}

/** O modo escolhido, se o agente o aceita; senão o primeiro que ele aceita (ex.: o Publicador depois da publicação, só com volta). */
export const afterRecipientFor = (recipient: MessageRecipient, chosen: AfterRecipient): AfterRecipient =>
  recipient.modes.includes(chosen) ? chosen : recipient.modes[0];

/** Fim com sucesso de todos os agentes: tarefa aprovada (ou concluída, sem verificação) ou publicação feita. */
export const isSuccessfulRunEnd = (status: RunStatus) => status === 'approved' || status === 'completed' || status === 'delivered';

/** Cor da situação da cópia isolada de cada repositório, no painel da execução (o texto e a dica vêm de `runs.workCopy`). */
export const WORK_COPY_STATE_COLOR: Record<WorkCopyState, MantineColor> = {
  pending: 'gray',
  open: 'blue',
  removed: 'gray',
  keptWithChanges: 'orange',
};

/** Cor do resultado de cada agente no painel da fila (a mesma da borda do círculo na coluna). */
export const RUN_AGENT_STATE_COLOR: Record<RunAgentState, MantineColor> = {
  succeeded: 'green',
  rejected: 'red',
  failed: 'red',
  active: 'blue',
  waiting: 'yellow',
  blocked: 'orange',
  stopped: 'dimmed',
  pending: 'dimmed',
  outside: 'dimmed',
};

/** Filtros do painel Acompanhar execuções, na ordem da barra (nulo = todas). O núcleo decide a situação (`Run::activity`). */
/** Execuções por página em Acompanhar execuções: as opções do seletor e a padrão. */
export const RUN_OVERVIEW_PAGE_SIZES = [5, 10, 20] as const;
export type RunOverviewPageSize = (typeof RUN_OVERVIEW_PAGE_SIZES)[number];
export const DEFAULT_RUN_OVERVIEW_PAGE_SIZE: RunOverviewPageSize = 10;

export const RUN_ACTIVITY_FILTERS: (RunActivity | null)[] = [null, 'running', 'waitingForUser', 'done', 'stopped'];

/** Nome e descrição de um filtro do painel Acompanhar execuções. */
export const runActivityFilterText = (activity: RunActivity | null) => messages().runs.activityFilters[activity ?? 'all'];
