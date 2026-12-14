import { create, type StoreApi, type UseBoundStore } from 'zustand';

import { errorMessage } from '../utils/errors';

/** O que a última leitura de uma aba da conversa trouxe do núcleo. */
export interface ConversationResourceEntry<T> {
  result: T | null;
  /** Falha da leitura inteira (ex.: YouTrack desconectado). */
  error: string | null;
  isLoading: boolean;
  loadedAt: number | null;
}

export interface ConversationResourceState<T> {
  byConversation: Record<string, ConversationResourceEntry<T>>;
  load: (conversationId: string) => Promise<void>;
  /** Lê de novo depois de mudar o pedido (ex.: o intervalo do diff): com uma leitura em andamento, outra vem logo depois dela. */
  reload: (conversationId: string) => void;
  /** Uma escrita que devolve o resultado atualizado (ex.: comentar na tarefa); a falha vai para quem chamou. */
  apply: (conversationId: string, write: (conversationId: string) => Promise<T>) => Promise<void>;
}

export type ConversationResourceStore<T> = UseBoundStore<StoreApi<ConversationResourceState<T>>>;

const EMPTY_ENTRY: ConversationResourceEntry<never> = { result: null, error: null, isLoading: false, loadedAt: null };

export const selectConversationResource =
  <T>(conversationId: string | null) =>
  (s: ConversationResourceState<T>): ConversationResourceEntry<T> =>
    (conversationId && s.byConversation[conversationId]) || EMPTY_ENTRY;

/** Cache por conversa de uma leitura do núcleo (abas Alterações e Tarefa): uma leitura por vez, o resultado fica até a próxima. */
export function createConversationResourceStore<T>(read: (conversationId: string) => Promise<T>): ConversationResourceStore<T> {
  return create<ConversationResourceState<T>>()((set, get) => {
    const pendingReloads = new Set<string>();
    const patch = (conversationId: string, changes: Partial<ConversationResourceEntry<T>>) =>
      set((s) => ({
        byConversation: { ...s.byConversation, [conversationId]: { ...(s.byConversation[conversationId] ?? EMPTY_ENTRY), ...changes } },
      }));
    return {
      byConversation: {},
      load: async (conversationId) => {
        if (get().byConversation[conversationId]?.isLoading) return;
        patch(conversationId, { isLoading: true });
        try {
          patch(conversationId, { result: await read(conversationId), error: null, isLoading: false, loadedAt: Date.now() });
        } catch (error) {
          patch(conversationId, { error: errorMessage(error), isLoading: false, loadedAt: Date.now() });
        }
        if (pendingReloads.delete(conversationId)) void get().load(conversationId);
      },
      apply: async (conversationId, write) => {
        const result = await write(conversationId);
        patch(conversationId, { result, error: null, loadedAt: Date.now() });
      },
      reload: (conversationId) => {
        if (!get().byConversation[conversationId]?.isLoading) {
          void get().load(conversationId);
          return;
        }
        pendingReloads.add(conversationId);
      },
    };
  });
}
