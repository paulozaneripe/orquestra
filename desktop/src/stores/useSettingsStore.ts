import { create } from 'zustand';
import { persist } from 'zustand/middleware';

import { DEFAULT_EFFORT, DEFAULT_PERMISSION_MODE } from '../config/chatSettings';
import { DEFAULT_RUN_OVERVIEW_PAGE_SIZE, type RunOverviewPageSize } from '../config/orchestration';
import { clampSidebarWidth, SIDEBAR_WIDTH } from '../config/layout';
import type { AfterRecipient, ConversationSummary, Effort, PermissionMode, ProviderInfo } from '../core/types';
import { DEFAULT_THEME_ID } from '../theme/themes';

const STORAGE_KEY = 'orquestra.settings';

/** O que vai na próxima mensagem; ao abrir uma conversa, passa a ser o dela. */
type ChatSelection = Pick<ConversationSummary, 'queueId' | 'providerId' | 'model' | 'effort' | 'permissionMode'>;

/** Agente escolhido no "Para:" de uma conversa de fila e como a execução segue depois dele. */
export interface RecipientChoice {
  agentId: string;
  after: AfterRecipient;
}

interface SettingsState {
  themeId: string;
  isSidebarOpen: boolean;
  sidebarWidth: number;
  /** Árvore dos arquivos ao lado do diff, na aba Alterações (aberta por padrão). */
  isChangesTreeOpen: boolean;
  providerId: string;
  model: string;
  effort: Effort;
  permissionMode: PermissionMode;
  /** "Para:" escolhido em cada conversa de fila (pelo id): vale nas próximas mensagens, até escolher outro ou o pedido novo. */
  recipientChoices: Record<string, RecipientChoice>;
  /** Execuções por página em Acompanhar execuções. */
  runOverviewPageSize: RunOverviewPageSize;
  selectRunOverviewPageSize: (size: RunOverviewPageSize) => void;
  /** Última versão do app cujas novidades foram mostradas (ou instalada pela configuração inicial); `null` antes disso. */
  lastSeenVersion: string | null;
  markVersionSeen: (version: string) => void;
  setTheme: (themeId: string) => void;
  toggleSidebar: () => void;
  toggleChangesTree: () => void;
  /** Ajusta a largura aos limites antes de gravar. */
  setSidebarWidth: (width: number) => void;
  selectModel: (providerId: string, model: string) => void;
  selectEffort: (effort: Effort) => void;
  selectPermissionMode: (mode: PermissionMode) => void;
  saveRecipientChoice: (conversationId: string, choice: RecipientChoice) => void;
  forgetRecipientChoice: (conversationId: string) => void;
  /**
   * Adota a seleção da conversa aberta. O modo de permissão vale em qualquer chat; modelo e esforço só vêm de chats livres
   * (no chat de fila eles são dos agentes) e o modelo só se o provedor dele estiver utilizável.
   */
  adoptConversationSelection: (selection: ChatSelection, providers: ProviderInfo[]) => void;
  /** Garante que a seleção aponta para um provedor utilizável; senão usa o primeiro pronto. */
  ensureUsableSelection: (providers: ProviderInfo[]) => void;
}

const isUsableModel = (providers: ProviderInfo[], providerId: string, model: string) => {
  const provider = providers.find((p) => p.id === providerId);
  return provider?.status === 'ready' && provider.models.some((m) => m.id === model);
};

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set, get) => ({
      themeId: DEFAULT_THEME_ID,
      isSidebarOpen: true,
      sidebarWidth: SIDEBAR_WIDTH.default,
      isChangesTreeOpen: true,
      // Sem escolha ainda: `ensureUsableSelection` pega o primeiro provedor pronto.
      providerId: '',
      model: '',
      effort: DEFAULT_EFFORT,
      permissionMode: DEFAULT_PERMISSION_MODE,
      recipientChoices: {},
      runOverviewPageSize: DEFAULT_RUN_OVERVIEW_PAGE_SIZE,
      selectRunOverviewPageSize: (runOverviewPageSize) => set({ runOverviewPageSize }),
      lastSeenVersion: null,
      markVersionSeen: (lastSeenVersion) => set({ lastSeenVersion }),
      setTheme: (themeId) => set({ themeId }),
      toggleSidebar: () => set((s) => ({ isSidebarOpen: !s.isSidebarOpen })),
      toggleChangesTree: () => set((s) => ({ isChangesTreeOpen: !s.isChangesTreeOpen })),
      setSidebarWidth: (width) => set({ sidebarWidth: clampSidebarWidth(width) }),
      selectModel: (providerId, model) => set({ providerId, model }),
      selectEffort: (effort) => set({ effort }),
      selectPermissionMode: (permissionMode) => set({ permissionMode }),
      saveRecipientChoice: (conversationId, choice) =>
        set((s) => ({ recipientChoices: { ...s.recipientChoices, [conversationId]: choice } })),
      forgetRecipientChoice: (conversationId) =>
        set((s) => {
          if (!(conversationId in s.recipientChoices)) return s;
          const { [conversationId]: _forgotten, ...recipientChoices } = s.recipientChoices;
          return { recipientChoices };
        }),
      adoptConversationSelection: ({ queueId, providerId, model, effort, permissionMode }, providers) => {
        set({ permissionMode });
        if (queueId) return;
        set({ effort });
        if (isUsableModel(providers, providerId, model)) set({ providerId, model });
      },
      ensureUsableSelection: (providers) => {
        const { providerId, model } = get();
        if (isUsableModel(providers, providerId, model)) return;
        const fallback = providers.find((p) => p.status === 'ready' && p.models.length > 0);
        if (fallback) set({ providerId: fallback.id, model: fallback.models[0].id });
      },
    }),
    {
      name: STORAGE_KEY,
      // O agente selecionado (agentId) de versões anteriores deixa de ser gravado: o chat agora é livre ou de uma fila.
      // Gravações anteriores ao esforço e ao modo de permissão ficam com os padrões (médio, ignorar permissões).
      partialize: ({
        themeId,
        isSidebarOpen,
        sidebarWidth,
        isChangesTreeOpen,
        providerId,
        model,
        effort,
        permissionMode,
        recipientChoices,
        runOverviewPageSize,
        lastSeenVersion,
      }) => ({
        themeId,
        isSidebarOpen,
        sidebarWidth,
        isChangesTreeOpen,
        providerId,
        model,
        effort,
        permissionMode,
        recipientChoices,
        runOverviewPageSize,
        lastSeenVersion,
      }),
    },
  ),
);
