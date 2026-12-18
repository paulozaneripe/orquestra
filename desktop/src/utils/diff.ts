import type { ChangedFile, MergeRequestOverview, RepositoryChanges } from '../core/types';
import { isBranchMerged } from './mergeRequests';

export type DiffLineKind = 'hunk' | 'added' | 'removed' | 'context' | 'note';

/** Uma linha do diff como a aba desenha: o tipo, os números (antes e depois) e o texto sem o marcador. */
export interface DiffLine {
  kind: DiffLineKind;
  oldNumber: number | null;
  newNumber: number | null;
  text: string;
}

const HUNK_HEADER = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@(.*)$/;

/** Linhas do patch (só trechos `@@`) com a numeração de cada lado, como no GitLab. */
export function diffLines(patch: string): DiffLine[] {
  const lines: DiffLine[] = [];
  let oldNumber = 0;
  let newNumber = 0;
  for (const line of patch.split('\n')) {
    const hunk = HUNK_HEADER.exec(line);
    if (hunk) {
      oldNumber = Number(hunk[1]);
      newNumber = Number(hunk[2]);
      lines.push({ kind: 'hunk', oldNumber: null, newNumber: null, text: line });
    } else if (line.startsWith('+')) {
      lines.push({ kind: 'added', oldNumber: null, newNumber: newNumber++, text: line.slice(1) });
    } else if (line.startsWith('-')) {
      lines.push({ kind: 'removed', oldNumber: oldNumber++, newNumber: null, text: line.slice(1) });
    } else if (line.startsWith('\\')) {
      // "\ No newline at end of file"
      lines.push({ kind: 'note', oldNumber: null, newNumber: null, text: line.slice(2) });
    } else {
      lines.push({ kind: 'context', oldNumber: oldNumber++, newNumber: newNumber++, text: line.slice(1) });
    }
  }
  return lines;
}

/** Totais de um conjunto de arquivos (cabeçalho da aba e de cada repositório). */
export function changeTotals(files: ChangedFile[]) {
  return files.reduce(
    (totals, file) => ({
      files: totals.files + 1,
      additions: totals.additions + file.additions,
      deletions: totals.deletions + file.deletions,
      uncommitted: totals.uncommitted + (file.uncommitted ? 1 : 0),
    }),
    { files: 0, additions: 0, deletions: 0, uncommitted: 0 },
  );
}

/** Arquivos sem commit em todos os repositórios: o contador do botão na barra. */
export const uncommittedCount = (repositories: RepositoryChanges[]) =>
  repositories.reduce((count, repository) => count + changeTotals(repository.files).uncommitted, 0);

/**
 * Repositórios que a aba Alterações mostra: sai a branch já mergeada, que não tem mais o que revisar, a não ser que a
 * cópia dela ainda guarde algo sem commit (o trabalho não some da tela).
 */
export const reviewableRepositories = (repositories: RepositoryChanges[], mergeRequests: MergeRequestOverview[]) =>
  repositories.filter(
    (repository) => !isBranchMerged(mergeRequests, repository.project, repository.branch) || changeTotals(repository.files).uncommitted > 0,
  );

/** Nome curto do projeto no GitLab (`grupo/sub/app` → `app`), para as pílulas. */
export const projectShortName = (project: string) => project.split('/').pop() || project;

/** Pasta e nome do arquivo, para o cabeçalho destacar o nome. */
export function splitPath(path: string): { folder: string; name: string } {
  const slash = path.lastIndexOf('/');
  return slash < 0 ? { folder: '', name: path } : { folder: path.slice(0, slash + 1), name: path.slice(slash + 1) };
}
