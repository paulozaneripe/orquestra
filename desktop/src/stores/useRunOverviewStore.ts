import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { CoreEvent, RunActivity, RunActivityCounts, RunOverview, RunOverviewCursor } from '../core/types';
import { errorMessage } from '../utils/errors';

/** Conversas por página do painel (o núcleo usa o mesmo padrão). */
const PAGE_SIZE = 30;
/** Espera antes de reler o painel depois de um evento: uma rajada de mudanças vira uma leitura só. */
const REFRESH_DELAY_MS = 600;

const NO_COUNTS: RunActivityCounts = { running: 0, waitingForUser: 0, done: 0, stopped: 0 };

interface RunOverviewState {
  /** Situação filtrada; nulo = todas. */
  activity: RunActivity | null;
  items: RunOverview[];
  counts: RunActivityCounts;
  nextCursor: RunOverviewCursor | null;
  isLoading: boolean;
  isLoadingMore: boolean;
  error: string | null;
  /** O painel está na tela: só então os eventos o releem. */
  isVisible: boolean;
  setVisible: (isVisible: boolean) => void;
  setActivity: (activity: RunActivity | null) => void;
  /** Relê as conversas já carregadas (pelo menos uma página), mantendo o filtro. */
  refresh: () => Promise<void>;
  loadMore: () => Promise<void>;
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
  items: [],
  counts: NO_COUNTS,
  nextCursor: null,
  isLoading: false,
  isLoadingMore: false,
  error: null,
  isVisible: false,

  setVisible: (isVisible) => {
    set({ isVisible });
    if (isVisible) void get().refresh();
  },

  setActivity: (activity) => {
    set({ activity, items: [], nextCursor: null });
    void get().refresh();
  },

  refresh: async () => {
    const request = ++latestRequest;
    const { activity, items } = get();
    set({ isLoading: true, error: null });
    try {
      const page = await coreClient.runOverview(activity, Math.max(items.length, PAGE_SIZE), null);
      if (request !== latestRequest) return;
      set({ items: page.items, counts: page.counts, nextCursor: page.nextCursor, isLoading: false });
    } catch (error) {
      if (request === latestRequest) set({ error: errorMessage(error), isLoading: false });
    }
  },

  loadMore: async () => {
    const { activity, nextCursor, isLoadingMore, isLoading } = get();
    if (!nextCursor || isLoadingMore || isLoading) return;
    const request = latestRequest;
    set({ isLoadingMore: true });
    try {
      const page = await coreClient.runOverview(activity, PAGE_SIZE, nextCursor);
      // Uma releitura no meio do caminho já trouxe a lista nova: esta página é de antes dela.
      if (request !== latestRequest) return;
      const known = new Set(get().items.map((item) => item.conversationId));
      set((s) => ({
        items: [...s.items, ...page.items.filter((item) => !known.has(item.conversationId))],
        counts: page.counts,
        nextCursor: page.nextCursor,
      }));
    } catch (error) {
      set({ error: errorMessage(error) });
    } finally {
      set({ isLoadingMore: false });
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
