import type { ConversationTask, RepositoryChanges } from '../core/types';
import { messages } from '../i18n';
import type { ConversationResourceEntry } from '../stores/conversationResource';

/** Por que a aba Alterações está desabilitada (nenhum arquivo alterado em nenhum repositório); nada = há o que mostrar. */
export function changesUnavailableReason(entry: ConversationResourceEntry<RepositoryChanges[]>): string | undefined {
  const repositories = entry.result ?? [];
  if (repositories.some((repository) => repository.files.length > 0)) return undefined;
  return entry.error ?? repositories.find((repository) => repository.error)?.error ?? messages().panels.rail.empty.changes;
}

/** Por que a aba Tarefa está desabilitada (nenhuma tarefa achada no YouTrack); nada = há o que mostrar. */
export function taskUnavailableReason(entry: ConversationResourceEntry<ConversationTask>): string | undefined {
  if (entry.result?.issue) return undefined;
  if (entry.error) return entry.error;
  const keys = entry.result?.keys ?? [];
  const rail = messages().panels.rail;
  return keys.length > 0 ? rail.taskNotFound(keys.join(', ')) : rail.empty.task;
}
