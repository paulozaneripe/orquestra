import { messages } from '../i18n';

/** Vistas da conversa de fila, na ordem da barra vertical. Chat é a padrão. */
export type ConversationView = 'chat' | 'mergeRequests' | 'changes' | 'task';

/** Ordem das vistas na barra (o nome de cada uma vem de `panels.rail.views`). */
export const CONVERSATION_VIEWS: ConversationView[] = ['chat', 'mergeRequests', 'changes', 'task'];

/** Vistas da barra: a Tarefa só com o YouTrack (opcional) conectado. */
export const conversationViews = (isYoutrackConnected: boolean): ConversationView[] =>
  isYoutrackConnected ? CONVERSATION_VIEWS : CONVERSATION_VIEWS.filter((view) => view !== 'task');

/**
 * Por que a vista ainda não tem o que mostrar (tooltip do botão desabilitado). Lido na hora do uso, no idioma em uso
 * (os getters evitam ler os textos no carregamento do módulo).
 */
export const CONVERSATION_VIEW_EMPTY: Record<Exclude<ConversationView, 'chat'>, string> = {
  get mergeRequests() {
    return messages().panels.rail.empty.mergeRequests;
  },
  get changes() {
    return messages().panels.rail.empty.changes;
  },
  get task() {
    return messages().panels.rail.empty.task;
  },
};
