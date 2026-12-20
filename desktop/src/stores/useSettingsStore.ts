import { create } from 'zustand';
import { persist } from 'zustand/middleware';

import { DEFAULT_EFFORT, DEFAULT_PERMISSION_MODE, FREE_CHAT_DEFAULT_EFFORT } from '../config/chatSettings';
import { DEFAULT_RUN_OVERVIEW_PAGE_SIZE, type RunOverviewPageSize } from '../config/orchestration';
import { clampSidebarWidth, SIDEBAR_WIDTH } from '../config/layout';
import type { AfterRecipient, ConversationSummary, Effort, ModelInfo, ModelRef, PermissionMode, ProviderInfo } from '../core/types';
import { DEFAULT_THEME_ID } from '../theme/themes';

const STORAGE_KEY = 'orquestra.settings';

/** O que vai na próxima mensagem; ao abrir uma conversa, passa a ser o dela. */
type ChatSelection = Pick<ConversationSummary, 'queueId' | 'providerId' | 'model' | 'effort' | 'permissionMode'>;

/** Orquestração inteligente (aba Orquestração das Configurações). */
export interface OrchestrationSettings {
  /** "Automático" no "Para:": o LLM do Orquestrador escolhe quem atende cada pedido. */
  isAutoRouting: boolean;
  /** O LLM do Orquestrador escolhido; nulo = o modelo pequeno do provedor do LLM global. */
  routerModel: { providerId: string; model: string } | null;
  /** Esforço do LLM do Orquestrador (só os níveis baixos são oferecidos). */
  routerEffort: Effort;
}

export const DEFAULT_ORCHESTRATION_SETTINGS: OrchestrationSettings = {
  isAutoRouting: true,
  routerModel: null,
  routerEffort: 'low',
};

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
  orchestration: OrchestrationSettings;
  updateOrchestration: (changes: Partial<OrchestrationSettings>) => void;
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
  /** Garante que a seleção aponta para um provedor utilizável; senão usa a do chat livre novo (`freeChatSelection`). */
  ensureUsableSelection: (providers: ProviderInfo[]) => void;
  /**
   * O modelo e o esforço que a pessoa escolheu por último à mão, num chat livre ou numa conversa: o chat livre novo começa
   * neles, também depois de reabrir o app. Abrir uma conversa com outro modelo não muda esta escolha.
   */
  freeChatChoice: ModelRef | null;
  /** Põe no seletor o modelo de um chat livre novo (`freeChatSelection`). */
  applyFreeChatSelection: (providers: ProviderInfo[]) => void;
}

const isUsableModel = (providers: ProviderInfo[], providerId: string, model: string) => {
  const provider = providers.find((p) => p.id === providerId);
  return provider?.status === 'ready' && provider.models.some((m) => m.id === model);
};

/**
 * Modelo de um chat livre novo: a última escolha da pessoa, se a conta dela estiver pronta; senão o primeiro modelo pequeno e
 * barato das contas prontas e, sem nenhum, o primeiro modelo pronto, no esforço baixo. Nulo sem nenhuma conta pronta.
 */
function freeChatSelection(providers: ProviderInfo[], choice: ModelRef | null): ModelRef | null {
  if (choice && isUsableModel(providers, choice.providerId, choice.model)) return choice;
  const ready = providers.filter((p) => p.status === 'ready');
  const pick = (provider: ProviderInfo, model: ModelInfo): ModelRef => ({
    providerId: provider.id,
    model: model.id,
    effort: FREE_CHAT_DEFAULT_EFFORT,
  });
  for (const provider of ready) {
    const small = provider.models.find((m) => m.isSmall);
    if (small) return pick(provider, small);
  }
  const fallback = ready.find((p) => p.models.length > 0);
  return fallback ? pick(fallback, fallback.models[0]) : null;
}

export const useSettingsStore = create<SettingsState>()(
  persist(
    (set, get) => ({
      themeId: DEFAULT_THEME_ID,
      isSidebarOpen: true,
      sidebarWidth: SIDEBAR_WIDTH.default,
      isChangesTreeOpen: true,
      // Sem escolha ainda: `applyFreeChatSelection` põe o primeiro modelo pequeno das contas prontas.
      providerId: '',
      model: '',
      effort: DEFAULT_EFFORT,
      permissionMode: DEFAULT_PERMISSION_MODE,
      recipientChoices: {},
      runOverviewPageSize: DEFAULT_RUN_OVERVIEW_PAGE_SIZE,
      orchestration: DEFAULT_ORCHESTRATION_SETTINGS,
      updateOrchestration: (changes) => set((s) => ({ orchestration: { ...s.orchestration, ...changes } })),
      selectRunOverviewPageSize: (runOverviewPageSize) => set({ runOverviewPageSize }),
      lastSeenVersion: null,
      markVersionSeen: (lastSeenVersion) => set({ lastSeenVersion }),
      setTheme: (themeId) => set({ themeId }),
      toggleSidebar: () => set((s) => ({ isSidebarOpen: !s.isSidebarOpen })),
      toggleChangesTree: () => set((s) => ({ isChangesTreeOpen: !s.isChangesTreeOpen })),
      setSidebarWidth: (width) => set({ sidebarWidth: clampSidebarWidth(width) }),
      // A escolha à mão vale para o chat em tela e fica lembrada para o próximo chat livre.
      selectModel: (providerId, model) => set((s) => ({ providerId, model, freeChatChoice: { providerId, model, effort: s.effort } })),
      selectEffort: (effort) => set((s) => ({ effort, freeChatChoice: { providerId: s.providerId, model: s.model, effort } })),
      freeChatChoice: null,
      applyFreeChatSelection: (providers) => {
        const selection = freeChatSelection(providers, get().freeChatChoice);
        if (selection) set({ providerId: selection.providerId, model: selection.model, effort: selection.effort });
      },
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
        if (!isUsableModel(providers, providerId, model)) get().applyFreeChatSelection(providers);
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
        orchestration,
        freeChatChoice,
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
        orchestration,
        freeChatChoice,
      }),
      // Gravações anteriores à orquestração inteligente ficam com os padrões (Automático ligado).
      merge: (persisted, current) => {
        const saved = persisted as Partial<SettingsState> | undefined;
        return { ...current, ...saved, orchestration: { ...DEFAULT_ORCHESTRATION_SETTINGS, ...saved?.orchestration } };
      },
    },
  ),
);
