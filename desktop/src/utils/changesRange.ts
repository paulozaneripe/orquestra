import type { BranchCommit, ChangesRange } from '../core/types';

/** Da base até a versão atual: o padrão da aba. */
export const WHOLE_BRANCH: ChangesRange = { from: null, to: null };

export const isWholeBranch = (range: ChangesRange) => range.from === null && range.to === null;

/** Posição na lista (do mais novo ao mais antigo): a versão atual vem antes de todos; a base, depois de todos. */
function positionOf(commits: BranchCommit[], hash: string | null, side: 'from' | 'to'): number {
  if (hash === null) return side === 'from' ? commits.length : -1;
  return commits.findIndex((commit) => commit.hash === hash);
}

/** O "de" vem antes do "até" (mesma regra do núcleo, em `ChangesRange::checked_against`). */
export const isInOrder = (commits: BranchCommit[], from: string | null, to: string | null) =>
  positionOf(commits, to, 'to') < positionOf(commits, from, 'from');

/** O commit anterior na branch; para o primeiro commit, a base (nulo). */
export function parentOf(commits: BranchCommit[], hash: string): string | null {
  const index = commits.findIndex((commit) => commit.hash === hash);
  return commits[index + 1]?.hash ?? null;
}

/** Só as mudanças de um commit: do anterior a ele até ele. */
export const singleCommitRange = (commits: BranchCommit[], hash: string): ChangesRange => ({ from: parentOf(commits, hash), to: hash });

export const isSingleCommit = (commits: BranchCommit[], range: ChangesRange) =>
  range.to !== null && range.from === parentOf(commits, range.to);
