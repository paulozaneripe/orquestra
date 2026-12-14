import type { MergeRequestOverview, PipelineSignal } from '../core/types';

/** Identidade de um MR na tela (o iid só é único dentro do projeto). */
export const mergeRequestKey = (mr: Pick<MergeRequestOverview, 'project' | 'iid'>) => `${mr.project}!${mr.iid}`;

/** Identidade de um comando ao GitLab: o job do MR, ou `null` para iniciar a pipeline. */
export const pipelineCommandKey = (mr: Pick<MergeRequestOverview, 'project' | 'iid'>, jobId: number | null) =>
  `${mergeRequestKey(mr)}#${jobId ?? 'pipeline'}`;

/** Identidade de uma ação no próprio MR (alternar o rascunho ou fechar). */
export const mergeRequestActionKey = (mr: Pick<MergeRequestOverview, 'project' | 'iid'>, action: 'draft' | 'close') =>
  `${mergeRequestKey(mr)}#${action}`;

/** Sinal da conversa na barra: rodando vence falhou, que vence passou (o que pede atenção primeiro). */
export function conversationPipelineSignal(mergeRequests: MergeRequestOverview[]): PipelineSignal | null {
  const signals = new Set(mergeRequests.map((mr) => mr.pipelineSignal));
  return (['running', 'failed', 'success'] as const).find((signal) => signals.has(signal)) ?? null;
}
