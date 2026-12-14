import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { McpServerDraft, McpServerView, ToolAccess } from '../core/types';
import { errorMessage } from '../utils/errors';

interface McpServerState {
  /** `null` até a primeira leitura. */
  servers: McpServerView[] | null;
  isLoading: boolean;
  loadError: string | null;
  /** Servidores com uma ação em andamento (ligar, reconectar, trocar acesso): os controles deles esperam. */
  busyIds: string[];
  load: () => Promise<void>;
  /** Grava (criação ou edição) e devolve a situação já conectada. */
  save: (draft: McpServerDraft) => Promise<McpServerView>;
  remove: (id: string) => Promise<void>;
  setEnabled: (id: string, enabled: boolean) => Promise<void>;
  setToolAccess: (id: string, tool: string, access: ToolAccess) => Promise<void>;
  reconnect: (id: string) => Promise<void>;
}

/** Troca o servidor pelo id, mantendo a ordem; um novo entra no fim. */
function upsert(servers: McpServerView[] | null, server: McpServerView): McpServerView[] {
  const list = servers ?? [];
  return list.some((s) => s.id === server.id) ? list.map((s) => (s.id === server.id ? server : s)) : [...list, server];
}

export const useMcpServerStore = create<McpServerState>()((set) => {
  /** Ação num servidor: marca como ocupado e guarda o que o núcleo devolveu. */
  const withServer = async (id: string, action: () => Promise<McpServerView>) => {
    set((s) => ({ busyIds: [...s.busyIds, id] }));
    try {
      const server = await action();
      set((s) => ({ servers: upsert(s.servers, server) }));
    } finally {
      set((s) => ({ busyIds: s.busyIds.filter((busy) => busy !== id) }));
    }
  };

  return {
    servers: null,
    isLoading: false,
    loadError: null,
    busyIds: [],

    load: async () => {
      set({ isLoading: true, loadError: null });
      try {
        set({ servers: await coreClient.listMcpServers() });
      } catch (error) {
        set({ loadError: errorMessage(error) });
      } finally {
        set({ isLoading: false });
      }
    },

    save: async (draft) => {
      const server = await coreClient.saveMcpServer(draft);
      set((s) => ({ servers: upsert(s.servers, server) }));
      return server;
    },

    remove: async (id) => {
      await coreClient.removeMcpServer(id);
      set((s) => ({ servers: (s.servers ?? []).filter((server) => server.id !== id) }));
    },

    setEnabled: (id, enabled) => withServer(id, () => coreClient.setMcpServerEnabled(id, enabled)),
    setToolAccess: (id, tool, access) => withServer(id, () => coreClient.setMcpToolAccess(id, tool, access)),
    reconnect: (id) => withServer(id, () => coreClient.reconnectMcpServer(id)),
  };
});
