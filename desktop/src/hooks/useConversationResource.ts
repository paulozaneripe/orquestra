import { useEffect } from 'react';

import { selectConversationResource, type ConversationResourceStore } from '../stores/conversationResource';

interface ConversationResourceOptions {
  /** Muda quando o que a aba mostra pode ter mudado (ex.: a execução andou): lê de novo. */
  refreshKey: string | null;
  isPanelOpen: boolean;
  /** Com a aba aberta, lê de novo a cada intervalo (ex.: agentes editando a cópia); nulo = não repete. */
  pollMs: number | null;
}

/**
 * Leitura de uma aba da conversa (Alterações, Tarefa): ao abrir a conversa, quando `refreshKey` muda e ao abrir a aba.
 * `conversationId` nulo: conversa sem repositórios, nada a ler.
 */
export function useConversationResource<T>(
  store: ConversationResourceStore<T>,
  conversationId: string | null,
  { refreshKey, isPanelOpen, pollMs }: ConversationResourceOptions,
) {
  const entry = store(selectConversationResource<T>(conversationId));
  const load = store((s) => s.load);

  useEffect(() => {
    if (conversationId) void load(conversationId);
  }, [conversationId, refreshKey, load]);

  useEffect(() => {
    if (conversationId && isPanelOpen) void load(conversationId);
  }, [conversationId, isPanelOpen, load]);

  useEffect(() => {
    if (!conversationId || !isPanelOpen || pollMs === null) return;
    const timer = window.setInterval(() => void load(conversationId), pollMs);
    return () => window.clearInterval(timer);
  }, [conversationId, isPanelOpen, pollMs, load]);

  return entry;
}
