import type { MergeRequestOverview, PipelineSignal } from '../core/types';

/** Identidade de um MR na tela (o iid só é único dentro do projeto). */
export const mergeRequestKey = (mr: Pick<MergeRequestOverview, 'project' | 'iid'>) => `${mr.project}!${mr.iid}`;

/** Identidade de um comando ao GitLab: o job do MR, ou `null` para iniciar a pipeline. */
export const pipelineCommandKey = (mr: Pick<MergeRequestOverview, 'project' | 'iid'>, jobId: number | null) =>
  `${mergeRequestKey(mr)}#${jobId ?? 'pipeline'}`;

/** Identidade de uma ação no próprio MR (alternar o rascunho ou fechar). */
export const mergeRequestActionKey = (mr: Pick<MergeRequestOverview, 'project' | 'iid'>, action: 'draft' | 'close') =>
  `${mergeRequestKey(mr)}#${action}`;

/** Filtros da aba MRs: os em andamento, os concluídos (mergeados ou fechados sem merge) ou todos. */
export type MergeRequestFilter = 'open' | 'done' | 'all';
export const MERGE_REQUEST_FILTERS: MergeRequestFilter[] = ['open', 'done', 'all'];

/** Em andamento: aberto (ou travado, que ainda não foi aceito nem fechado). */
export const isOpenMergeRequest = (mr: Pick<MergeRequestOverview, 'state'>) => mr.state === 'opened' || mr.state === 'locked';

export function matchesMergeRequestFilter(mr: Pick<MergeRequestOverview, 'state'>, filter: MergeRequestFilter): boolean {
  if (filter === 'all') return true;
  return isOpenMergeRequest(mr) === (filter === 'open');
}

/** Filtro com que a aba abre: os abertos, a não ser que só haja MRs concluídos. */
export function defaultMergeRequestFilter(mergeRequests: Pick<MergeRequestOverview, 'state'>[]): MergeRequestFilter {
  return mergeRequests.length > 0 && !mergeRequests.some(isOpenMergeRequest) ? 'done' : 'open';
}

/** Os abertos primeiro; a ordem do núcleo vale dentro de cada grupo. */
export const openMergeRequestsFirst = <T extends Pick<MergeRequestOverview, 'state'>>(mergeRequests: T[]) =>
  [...mergeRequests].sort((a, b) => Number(isOpenMergeRequest(b)) - Number(isOpenMergeRequest(a)));

/** A branch do projeto já foi aceita: algum MR que sai dela está mergeado no host. */
export function isBranchMerged(mergeRequests: MergeRequestOverview[], project: string, branch: string): boolean {
  return mergeRequests.some(
    (mr) => mr.state === 'merged' && mr.sourceBranch === branch && mr.project.toLowerCase() === project.toLowerCase(),
  );
}

/** Sinal da conversa na barra: rodando vence falhou, que vence passou (o que pede atenção primeiro). */
export function conversationPipelineSignal(mergeRequests: MergeRequestOverview[]): PipelineSignal | null {
  const signals = new Set(mergeRequests.map((mr) => mr.pipelineSignal));
  return (['running', 'failed', 'success'] as const).find((signal) => signals.has(signal)) ?? null;
}
