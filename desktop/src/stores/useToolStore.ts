import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { ToolActivity, ToolGroup } from '../core/types';
import { errorMessage } from '../utils/errors';

interface ToolState {
  /** messageId -> chamadas de ferramenta da resposta, na ordem em que começaram. */
  callsByMessage: Record<string, ToolActivity[]>;
  /** Chamadas com a aprovação sendo enviada (os botões esperam o núcleo). */
  resolvingCallIds: string[];
  catalog: ToolGroup[] | null;
  isLoadingCatalog: boolean;
  catalogError: string | null;
  applyActivity: (activity: ToolActivity) => void;
  /** Chamadas gravadas no histórico, lidas com as mensagens. */
  loadCalls: (calls: ToolActivity[]) => void;
  /** `args`: aprovada com os argumentos que o usuário ajustou (a fila revisada no editor). */
  resolveApproval: (callId: string, approved: boolean, args?: unknown) => Promise<void>;
  loadCatalog: () => Promise<void>;
  /** O núcleo reiniciou: as chamadas em andamento foram encerradas por ele. */
  reset: () => void;
}

/** Insere ou atualiza a chamada pelo id, mantendo a ordem de início. */
function upsertCall(calls: ToolActivity[], activity: ToolActivity): ToolActivity[] {
  const index = calls.findIndex((c) => c.callId === activity.callId);
  if (index === -1) return [...calls, activity];
  const copy = [...calls];
  copy[index] = activity;
  return copy;
}

export const useToolStore = create<ToolState>()((set) => ({
  callsByMessage: {},
  resolvingCallIds: [],
  catalog: null,
  isLoadingCatalog: false,
  catalogError: null,

  applyActivity: (activity) =>
    set((s) => ({
      callsByMessage: { ...s.callsByMessage, [activity.messageId]: upsertCall(s.callsByMessage[activity.messageId] ?? [], activity) },
    })),

  loadCalls: (calls) =>
    set((s) => {
      const callsByMessage = { ...s.callsByMessage };
      for (const call of calls) {
        const current = callsByMessage[call.messageId] ?? [];
        // Um tool.activity chegado durante a leitura é mais novo que o histórico: a chamada já conhecida fica como está.
        if (!current.some((c) => c.callId === call.callId)) callsByMessage[call.messageId] = [...current, call];
      }
      return { callsByMessage };
    }),

  resolveApproval: async (callId, approved, args) => {
    set((s) => ({ resolvingCallIds: [...s.resolvingCallIds, callId] }));
    try {
      // O novo estado da chamada chega por tool.activity (fonte da verdade).
      await coreClient.resolveToolApproval(callId, approved, args);
    } finally {
      set((s) => ({ resolvingCallIds: s.resolvingCallIds.filter((id) => id !== callId) }));
    }
  },

  loadCatalog: async () => {
    set({ isLoadingCatalog: true, catalogError: null });
    try {
      set({ catalog: await coreClient.toolCatalog() });
    } catch (error) {
      set({ catalogError: errorMessage(error) });
    } finally {
      set({ isLoadingCatalog: false });
    }
  },

  reset: () => set({ callsByMessage: {}, resolvingCallIds: [] }),
}));

const NO_CALLS: ToolActivity[] = [];

export const selectMessageToolCalls =
  (messageId: string) =>
  (s: ToolState): ToolActivity[] =>
    s.callsByMessage[messageId] ?? NO_CALLS;
