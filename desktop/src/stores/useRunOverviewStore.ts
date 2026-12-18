import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { RunOverviewPageSize } from '../config/orchestration';
import type { CoreEvent, RunActivity, RunActivityCounts, RunOverview } from '../core/types';
import { errorMessage } from '../utils/errors';
import { useSettingsStore } from './useSettingsStore';

/** Espera antes de reler o painel depois de um evento: uma rajada de mudanças vira uma leitura só. */
const REFRESH_DELAY_MS = 600;

const NO_COUNTS: RunActivityCounts = { running: 0, waitingForUser: 0, done: 0, stopped: 0 };

interface RunOverviewState {
  /** Situação filtrada; nulo = todas. */
  activity: RunActivity | null;
  /** Página na tela, a partir de 1. O tamanho dela é uma preferência (`runOverviewPageSize`). */
  page: number;
  items: RunOverview[];
  counts: RunActivityCounts;
  /** Conversas no filtro, em todas as páginas. */
  total: number;
  isLoading: boolean;
  error: string | null;
  /** O painel está na tela: só então os eventos o releem. */
  isVisible: boolean;
  setVisible: (isVisible: boolean) => void;
  setActivity: (activity: RunActivity | null) => void;
  setPage: (page: number) => void;
  /** Relê a página na tela, mantendo o filtro (a última página que ainda existe, se a lista encolheu). */
  refresh: () => Promise<void>;
  /** Execução ou conversa mudou: relê o painel aberto, depois de uma pausa curta. */
  applyCoreEvent: (event: CoreEvent) => void;
  /** Relê o painel, se estiver na tela, depois de uma pausa curta (ex.: uma conversa excluída). */
  scheduleRefresh: () => void;
}

/** Cada leitura recebe um número: só a mais recente vale (uma troca de filtro não é sobrescrita por uma leitura antiga). */
let latestRequest = 0;
let refreshTimer: ReturnType<typeof setTimeout> | null = null;

export const useRunOverviewStore = create<RunOverviewState>()((set, get) => ({
  activity: null,
  page: 1,
  items: [],
  counts: NO_COUNTS,
  total: 0,
  isLoading: false,
  error: null,
  isVisible: false,

  setVisible: (isVisible) => {
    set({ isVisible });
    if (isVisible) void get().refresh();
  },

  setActivity: (activity) => {
    set({ activity, page: 1, items: [] });
    void get().refresh();
  },

  setPage: (page) => {
    set({ page });
    void get().refresh();
  },

  refresh: async () => {
    const request = ++latestRequest;
    const { activity, page } = get();
    const pageSize = useSettingsStore.getState().runOverviewPageSize;
    set({ isLoading: true, error: null });
    try {
      const result = await coreClient.runOverview(activity, pageSize, (page - 1) * pageSize);
      if (request !== latestRequest) return;
      const lastPage = Math.max(1, Math.ceil(result.total / pageSize));
      if (page > lastPage) {
        set({ page: lastPage });
        void get().refresh();
        return;
      }
      set({ items: result.items, counts: result.counts, total: result.total, isLoading: false });
    } catch (error) {
      if (request === latestRequest) set({ error: errorMessage(error), isLoading: false });
    }
  },

  applyCoreEvent: (event) => {
    if (event.method !== 'run.updated' && event.method !== 'conversation.updated') return;
    get().scheduleRefresh();
  },

  scheduleRefresh: () => {
    if (!get().isVisible) return;
    if (refreshTimer) clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => {
      refreshTimer = null;
      void get().refresh();
    }, REFRESH_DELAY_MS);
  },
}));

/** Troca quantas execuções cabem numa página e volta para a primeira. */
export function selectRunOverviewPageSize(size: RunOverviewPageSize) {
  useSettingsStore.getState().selectRunOverviewPageSize(size);
  useRunOverviewStore.getState().setPage(1);
}
