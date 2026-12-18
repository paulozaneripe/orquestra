import type { MantineColor } from '@mantine/core';

import type { MergeRequestOverview, PipelineSignal, ThreadCounts } from '../core/types';
import { messages } from '../i18n';
import { INTEGRATION_LABEL } from './tools';

/** Com pipeline andando, a aba MRs e o sinal da barra se atualizam sozinhos neste intervalo. */
export const MERGE_REQUEST_POLL_MS = 15_000;

/** Cor do ponto do sinal da pipeline na barra da conversa (o texto do tooltip vem de `panels.pipelineSignal`). */
export const PIPELINE_SIGNAL_COLOR: Record<PipelineSignal, MantineColor> = {
  running: 'blue',
  success: 'green',
  failed: 'red',
};

/** Cor dos status do GitLab (pipelines e jobs); o que não está aqui fica cinza. */
const STATUS_COLOR: Record<string, MantineColor> = {
  success: 'green',
  success_with_warnings: 'orange',
  failed: 'red',
  running: 'blue',
  pending: 'yellow',
  created: 'yellow',
  preparing: 'yellow',
  waiting_for_resource: 'yellow',
  scheduled: 'yellow',
  manual: 'violet',
};

export const gitlabStatusColor = (status: string): MantineColor => STATUS_COLOR[status] ?? 'gray';

/** Nome dos status do GitLab na tela; um status desconhecido aparece como o GitLab o chama. */
export function gitlabStatusLabel(status: string): string {
  const labels: Record<string, string> = messages().panels.gitlabStatus;
  return labels[status] ?? status;
}

/** Tipos de thread aberta, na ordem dos cartões (o nome vem de `panels.mergeRequests.threadKinds`). */
export const THREAD_KINDS: { key: keyof ThreadCounts; color: MantineColor }[] = [
  { key: 'blockers', color: 'red' },
  { key: 'warnings', color: 'orange' },
  { key: 'suggestions', color: 'blue' },
  { key: 'others', color: 'gray' },
];

/** Cor do estado do MR no GitLab; o que não está aqui fica cinza. */
const MERGE_REQUEST_STATE_COLOR: Record<string, MantineColor> = {
  opened: 'green',
  merged: 'violet',
  closed: 'gray',
  locked: 'gray',
};

/** Estado do MR no GitLab na tela; um estado desconhecido aparece como o GitLab o chama. */
export function mergeRequestStateOf(state: string): { label: string; color: MantineColor } {
  const labels: Record<string, string> = messages().panels.mergeRequests.states;
  return { label: labels[state] ?? state, color: MERGE_REQUEST_STATE_COLOR[state] ?? 'gray' };
}

/** Rascunho ou pronto para revisão, num MR aberto (no GitLab, o prefixo "Draft:" do título). */
export const MERGE_REQUEST_READINESS_COLOR: Record<'draft' | 'ready', MantineColor> = {
  draft: 'yellow',
  ready: 'blue',
};

/** Número do MR como o host o escreve: `!123` no GitLab, `#123` no GitHub. */
export const mergeRequestReference = (mr: Pick<MergeRequestOverview, 'codeHost' | 'iid'>) =>
  `${mr.codeHost === 'github' ? '#' : '!'}${mr.iid}`;

/** Nome do host do MR na tela. */
export const mergeRequestHost = (mr: Pick<MergeRequestOverview, 'codeHost'>) => INTEGRATION_LABEL[mr.codeHost];

/** MR aberto cuja branch está atrás da branch alvo: cabe pedir a sincronização. */
export const isBehindTarget = (mr: MergeRequestOverview) => mr.state === 'opened' && (mr.behindTargetCommits ?? 0) > 0;

/** Pedido levado ao chat para sincronizar as branches atrasadas com as alvo: uma linha por MR e o que fazer em cada uma. */
export function syncWithTargetRequest(mergeRequests: MergeRequestOverview[]): string {
  const t = messages().panels.mergeRequests.syncRequest;
  const behind = mergeRequests.filter(isBehindTarget);
  const branches = behind.map((mr) => t.branch(mr.project, mr.sourceBranch, mr.targetBranch, mr.behindTargetCommits ?? 0));
  return [behind.length === 1 ? t.one : t.many, ...branches, '', t.steps].join('\n');
}
