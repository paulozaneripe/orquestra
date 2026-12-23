import type { MantineColor } from '@mantine/core';

import {
  canDeliver,
  currentAgentId,
  isJudgeStep,
  isWaitingForUser,
  resolverOfOpenBlocker,
  RUN_STATUS_COLOR,
  runStatusLabel,
} from '../config/orchestration';
import type { AgentProfile, Message, Run, Verdict } from '../core/types';
// `messages` aqui são as respostas da execução: os textos da tela vêm de `uiTexts`.
import { messages as uiTexts } from '../i18n';

/** O que o progresso dos agentes lê de cada resposta: a conversa aberta passa as mensagens; o painel Acompanhar execuções,
 * as respostas sem o texto (`RunStep`). */
export type RunMessage = Pick<Message, 'agentId' | 'runId' | 'step' | 'verdict' | 'status'>;

/** Situação de um agente na coluna da fila: a borda do círculo mostra cada uma. */
/** `outside`: um agente da fila que não faz parte deste pedido (pedido com escopo). */
export type RunAgentState = 'succeeded' | 'rejected' | 'failed' | 'active' | 'waiting' | 'blocked' | 'stopped' | 'pending' | 'outside';

export interface RunAgentProgress {
  agentId: string;
  state: RunAgentState;
  /** O que ele fez, por extenso (ex.: "aprovou", "reprovou na volta 1", "não chegou"). */
  result: string;
}

/** Mensagens da tentativa atual da execução: depois da última implementação (as reprovações anteriores ficam para trás). */
function currentAttempt(ofRun: RunMessage[]): RunMessage[] {
  let lastImplementation = -1;
  ofRun.forEach((m, index) => {
    if (m.step === 'implementation') lastImplementation = index;
  });
  return lastImplementation === -1 ? ofRun : ofRun.slice(lastImplementation);
}

/** Veredito de cada agente nas mensagens (Testador e o painel do Revisor; os votos dos juízes ficam de fora). */
function verdictsOf(messages: RunMessage[]): Record<string, Verdict> {
  const verdicts: Record<string, Verdict> = {};
  for (const m of messages) {
    if (m.agentId && m.verdict && m.step !== 'judgeReview' && m.step !== 'judgeDebate') verdicts[m.agentId] = m.verdict;
  }
  return verdicts;
}

/** Em que volta cada agente reprovou por último: a n-ésima reprovação da execução gerou a volta n. */
function lastRejectionRounds(ofRun: RunMessage[]): Record<string, number> {
  const rounds: Record<string, number> = {};
  let rejections = 0;
  for (const m of ofRun) {
    if (!m.agentId || m.verdict !== 'rejected' || m.step === 'judgeReview' || m.step === 'judgeDebate') continue;
    rejections += 1;
    rounds[m.agentId] = rejections;
  }
  return rounds;
}

/** Última resposta do agente na execução, em qualquer situação. */
const lastReplyOf = (ofRun: RunMessage[], agentId: string) => [...ofRun].reverse().find((m) => m.agentId === agentId);

/**
 * Última resposta do agente que não foi cancelada: num painel, a falha de um juiz cancela os outros, e é a falha que conta.
 */
const lastSettledReplyOf = (ofRun: RunMessage[], agentId: string) =>
  [...ofRun].reverse().find((m) => m.agentId === agentId && m.status !== 'cancelled');

/**
 * Agente cuja resposta deu erro e parou a execução (o da vez), se ele pode continuar dali: é quem ganha "Trocar LLM" e
 * "Continuar". Nulo quando a falha foi outra (a conferência do MR, um agente sem LLM...).
 */
export function failedAgentId(run: Run, messages: RunMessage[], resumable: string[]): string | null {
  const agentId = currentAgentId(run);
  // Quem o usuário escolheu para resolver o bloqueio continua dele mesmo fora do pedido.
  const isChosenResolver = run.hasOpenBlocker && agentId === run.chosenResolverId;
  if (run.status !== 'failed' || !agentId || !(resumable.includes(agentId) || isChosenResolver)) return null;
  const ofRun = messages.filter((m) => m.runId === run.id);
  return lastSettledReplyOf(ofRun, agentId)?.status === 'error' ? agentId : null;
}

/**
 * Agente interrompido no meio da resposta (parar ou "Enviar agora"), se ele pode continuar dali seguindo a fila: a próxima
 * mensagem vai para ele, salvo outra escolha (como o pedido novo, do início da fila). Um plano descartado não conta: a
 * resposta do Planejador terminou.
 */
export function interruptedAgentId(run: Run, messages: RunMessage[], resumable: string[]): string | null {
  const agentId = run.agentIds[run.nextIndex];
  if (run.status !== 'cancelled' || !agentId || !resumable.includes(agentId)) return null;
  const lastReply = lastReplyOf(
    messages.filter((m) => m.runId === run.id),
    agentId,
  );
  return lastReply?.status === 'cancelled' || lastReply?.status === 'streaming' ? agentId : null;
}

/** Quem está na vez quando a execução parou: o estado dele depende de como ela terminou. */
function stateAtCurrent(run: Run, ofRun: RunMessage[], agentId: string): Omit<RunAgentProgress, 'agentId'> {
  const t = uiTexts().runs.agentProgress;
  const lastReply = lastReplyOf(ofRun, agentId);
  const wasInterrupted = lastReply && (lastReply.status === 'cancelled' || lastReply.status === 'streaming');
  switch (run.status) {
    case 'running':
      return { state: 'active', result: run.hasOpenBlocker && resolverOfOpenBlocker(run) === agentId ? t.analyzingBlocker : t.running };
    case 'awaitingPlanApproval':
      return { state: 'pending', result: t.awaitsPlanApproval };
    case 'awaitingBlockerAnswer':
      return { state: 'waiting', result: t.awaitsBlockerAnswer };
    case 'awaitingStepApproval':
      return { state: 'waiting', result: t.awaitsResultApproval };
    case 'awaitingRecovery':
      return { state: 'waiting', result: t.awaitsRecovery };
    case 'rejected':
      return { state: 'rejected', result: t.rejected };
    case 'blocked':
      return { state: 'blocked', result: t.stoppedAtBlocker };
    case 'failed':
      return lastSettledReplyOf(ofRun, agentId)?.status === 'error'
        ? { state: 'failed', result: t.failed }
        : { state: 'pending', result: t.notReached };
    case 'cancelled':
      return wasInterrupted ? { state: 'stopped', result: t.stopped } : { state: 'pending', result: t.notReached };
    default:
      return { state: 'pending', result: t.notReached };
  }
}

/**
 * Situação de cada agente da execução, na ordem de `run.agentIds`. Atuou quem está antes de `nextIndex` (com o veredito da
 * tentativa atual); o da vez depende de como a execução está; os seguintes ainda não chegaram, ou reprovaram numa volta
 * anterior e vão atuar de novo. `publishAgentIds`: os da fila que só atuam ao publicar, mostrados no fim de um pedido.
 */
/**
 * A fila inteira na ordem dela: os agentes da execução como estão e, entre eles, os que ficaram fora deste pedido (um
 * pedido com escopo atua só numa parte da fila). Se a execução não cabe na ordem da fila (a fila mudou depois), fica como
 * estava.
 */
export function withAgentsOutsideRequest(progress: RunAgentProgress[], queueAgentIds: string[]): RunAgentProgress[] {
  const outside = uiTexts().runs.agentProgress.outsideRequest;
  let next = 0;
  const merged = queueAgentIds.map((agentId): RunAgentProgress => {
    if (progress[next]?.agentId !== agentId) return { agentId, state: 'outside', result: outside };
    next += 1;
    return progress[next - 1];
  });
  return next === progress.length ? merged : progress;
}

export function runAgentsProgress(run: Run, messages: RunMessage[], publishAgentIds: string[] = []): RunAgentProgress[] {
  // Numa mensagem com volta só o da vez atua: os outros ficam como estavam antes dela.
  const beforeDetour = run.returnPoint
    ? runAgentsProgress({ ...run, ...run.returnPoint, returnPoint: null }, messages, publishAgentIds)
    : null;
  const t = uiTexts().runs.agentProgress;
  const ofRun = messages.filter((m) => m.runId === run.id);
  // Na publicação, quem atuou antes foi da execução aprovada: vale o último veredito de cada um na conversa.
  const verdicts = verdictsOf(run.kind === 'delivery' ? messages : currentAttempt(ofRun));
  const rejectionRounds = lastRejectionRounds(ofRun);
  const isFinished = run.status !== 'running' && !isWaitingForUser(run);
  // Com um bloqueio aberto, quem o mandou para trás é o autor da última implementação.
  const blockerSender = run.hasOpenBlocker ? [...ofRun].reverse().find((m) => m.step === 'implementation')?.agentId : undefined;
  // Quem o usuário escolheu para resolver o bloqueio, de fora do pedido (o Publicador...), atua sem tirar a vez do Desenvolvedor.
  const acting = currentAgentId(run);
  const guestResolver = run.hasOpenBlocker && acting === run.chosenResolverId && !run.agentIds.includes(acting ?? '') ? acting : undefined;
  // Quem atua na publicação espera no fim, salvo num pedido com escopo que não tem o que publicar (sem o Desenvolvedor).
  const awaitsPublication = run.kind === 'task' && (!run.scope || run.publishes);
  // Sem repositório, o aviso final é uma resposta da tarefa, fora da lista de agentes que podem retomá-la.
  // Depois de uma chamada com volta, a última resposta pode ser de outro agente.
  // Se a fila voltou a andar, só o aviso desta passagem pode concluir o Publicador.
  const settled = run.status === 'approved' || run.status === 'completed';
  const lastStep = settled ? [...ofRun].reverse().find((message) => message.step === 'delivery') : ofRun.at(-1);
  const notice = !run.repositories.length && run.nextIndex >= run.agentIds.length && lastStep?.step === 'delivery' ? lastStep : null;
  const upcoming: RunAgentProgress[] = awaitsPublication
    ? publishAgentIds
        .filter((id) => !run.agentIds.includes(id))
        .map((agentId, index): RunAgentProgress => {
          if (agentId === guestResolver) return { agentId, ...stateAtCurrent(run, ofRun, agentId) };
          const previous = beforeDetour?.find((item) => item.agentId === agentId);
          if (previous) return previous;
          if (notice?.agentId === agentId) {
            if (notice.status === 'streaming' && run.status === 'running') return { agentId, state: 'active', result: t.running };
            if (notice.status === 'complete') return { agentId, state: 'succeeded', result: t.completed };
            if (run.status === 'cancelled' || run.status === 'failed') return { agentId, ...stateAtCurrent(run, ofRun, agentId) };
          }
          return { agentId, state: 'pending', result: index === 0 ? t.actsOnPublish : t.actsAfterPublication };
        })
    : [];
  const progress = run.agentIds.map((agentId, index): RunAgentProgress => {
    if (beforeDetour && index !== run.nextIndex) return beforeDetour[index];
    // O Publicador pode responder e a publicação falhar depois, na conferência do MR no GitLab (a vez continua nele).
    const isFailedPublication =
      run.kind === 'delivery' &&
      run.status === 'failed' &&
      !run.isPublished &&
      index === run.nextIndex &&
      lastReplyOf(ofRun, agentId)?.status === 'complete';
    if (isFailedPublication) return { agentId, state: 'failed', result: t.publicationUnfinished };
    if (index < run.nextIndex) {
      const verdict = verdicts[agentId];
      if (verdict === 'rejected') return { agentId, state: 'rejected', result: t.rejected };
      return { agentId, state: 'succeeded', result: verdict === 'approved' ? t.approved : t.completed };
    }
    if (index === run.nextIndex && guestResolver) return { agentId, state: 'blocked', result: t.sentBlocker };
    if (index === run.nextIndex) return { agentId, ...stateAtCurrent(run, ofRun, agentId) };
    if (agentId === blockerSender) return { agentId, state: 'blocked', result: t.sentBlocker };
    const round = rejectionRounds[agentId];
    if (round) return { agentId, state: 'pending', result: t.rejectedInRound(round) };
    return { agentId, state: 'pending', result: isFinished ? t.notReached : t.waiting };
  });
  return [...progress, ...upcoming];
}

/** Texto curto da situação da execução, com quem atua ou quem espera a resposta (ex.: "Desenvolvedor atuando"). */
export function runStatusText(run: Run, agents: AgentProfile[], statusLabel: string, progress: RunAgentProgress[]): string {
  const actingId = currentAgentId(run) ?? progress.find((item) => item.state === 'active')?.agentId;
  const current = agents.find((a) => a.id === actingId);
  const t = uiTexts().runs.statusText;
  if (run.status === 'running' && current) return t.acting(current.name);
  if (run.status === 'awaitingBlockerAnswer' && current) return t.awaitsYourAnswer(current.name);
  if (run.status === 'awaitingStepApproval' && current) return t.awaitsYourApproval(current.name);
  if (run.status === 'awaitingRecovery') return t.awaitsYourDecision;
  return statusLabel;
}

/** Votos de um painel de juízes. */
export interface PanelVotes {
  approved: number;
  rejected: number;
}

/**
 * Votos da última vez que o painel do Revisor decidiu na conversa: a rodada final antes do veredito (o debate, se houve;
 * senão a avaliação). Nulo se nenhum painel decidiu ainda.
 */
export function lastPanelVotes(messages: RunMessage[]): PanelVotes | null {
  const verdictIndex = messages.map((m) => m.step).lastIndexOf('verdict');
  if (verdictIndex === -1) return null;
  let start = verdictIndex;
  while (start > 0 && isJudgeStep(messages[start - 1].step)) start -= 1;
  const round = messages.slice(start, verdictIndex);
  const finalStep = round.some((m) => m.step === 'judgeDebate') ? 'judgeDebate' : 'judgeReview';
  const votes = round.filter((m) => m.step === finalStep && m.verdict);
  if (votes.length === 0) return null;
  return { approved: votes.filter((m) => m.verdict === 'approved').length, rejected: votes.filter((m) => m.verdict === 'rejected').length };
}

/** Selo da situação da conversa no painel: quem atua ou espera, ou a situação da execução mais recente. */
export function runOverviewStatus(run: Run, agents: AgentProfile[], progress: RunAgentProgress[]): { label: string; color: MantineColor } {
  // Uma tarefa aprovada que espera o usuário publicar (sem isso, o selo diria só "Aprovada").
  if (run.kind === 'task' && canDeliver(run)) return { label: uiTexts().runs.awaitingPublication, color: 'yellow' };
  return { label: runStatusText(run, agents, runStatusLabel(run.status), progress), color: RUN_STATUS_COLOR[run.status] };
}
