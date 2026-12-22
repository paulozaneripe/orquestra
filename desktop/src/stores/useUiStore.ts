import { create } from 'zustand';

import type { QueueDraft } from '../core/types';

export type SettingsTab = 'general' | 'agents' | 'appearance' | 'notifications' | 'providers' | 'mcp' | 'git' | 'repositories' | 'about';

/** Editor de agente aberto: criação, ou edição do agente indicado. */
export type AgentEditorTarget = { mode: 'create' } | { mode: 'edit'; agentId: string };

/** Editor de fila aberto: criação (a partir da fila padrão), edição da fila indicada, ou a prévia da fila que o chat livre quer criar (`callId` da aprovação dela; aprovar
 * no editor cria a fila como ficou). */
export type QueueEditorTarget =
  /** `draft`: a fila nova já vem preenchida (ex.: a cópia da fila padrão, para personalizar). */
  { mode: 'create'; draft?: QueueDraft } | { mode: 'edit'; queueId: string } | { mode: 'preview'; callId: string; draft: QueueDraft };

/** Editor de AGENTS.md aberto: o texto global ou o específico de um provedor. */
export type AgentsMdEditorTarget = { scope: 'global' } | { scope: 'provider'; providerId: string };

/** Editor de servidor MCP personalizado aberto: cadastro novo, ou edição do servidor indicado. */
export type McpServerEditorTarget = { mode: 'create' } | { mode: 'edit'; serverId: string };

/** O que a área principal mostra: a conversa (padrão) ou o painel Acompanhar execuções. */
export type MainView = 'chat' | 'runOverview';

interface UiState {
  mainView: MainView;
  settingsTab: SettingsTab | null;
  agentEditor: AgentEditorTarget | null;
  queueEditor: QueueEditorTarget | null;
  agentsMdEditor: AgentsMdEditorTarget | null;
  mcpServerEditor: McpServerEditorTarget | null;
  isSearchOpen: boolean;
  /** Texto para a caixa de mensagem do chat livre (ex.: o começo do pedido de uma fila); a tela de chat consome e limpa. */
  composerPrefill: string | null;
  openRunOverview: () => void;
  /** Volta à conversa (abrir uma conversa ou começar um chat sempre volta). */
  showChat: () => void;
  openSettings: (tab?: SettingsTab) => void;
  closeSettings: () => void;
  openAgentEditor: (target: AgentEditorTarget) => void;
  closeAgentEditor: () => void;
  openQueueEditor: (target: QueueEditorTarget) => void;
  closeQueueEditor: () => void;
  openAgentsMdEditor: (target: AgentsMdEditorTarget) => void;
  closeAgentsMdEditor: () => void;
  openMcpServerEditor: (target: McpServerEditorTarget) => void;
  closeMcpServerEditor: () => void;
  openSearch: () => void;
  closeSearch: () => void;
  prefillComposer: (text: string) => void;
  clearComposerPrefill: () => void;
}

/**
 * Com um editor aberto por cima (agente, AGENTS.md ou servidor MCP), os modais de baixo ignoram o Esc (senão fecharia todos
 * e perderia edições).
 */
export const selectIsStackedEditorOpen = (s: UiState) => s.agentEditor !== null || s.agentsMdEditor !== null || s.mcpServerEditor !== null;

/** Estado efêmero de interface (não persistido). */
export const useUiStore = create<UiState>()((set) => ({
  mainView: 'chat',
  settingsTab: null,
  agentEditor: null,
  queueEditor: null,
  agentsMdEditor: null,
  mcpServerEditor: null,
  isSearchOpen: false,
  composerPrefill: null,
  openRunOverview: () => set({ mainView: 'runOverview' }),
  showChat: () => set({ mainView: 'chat' }),
  openSettings: (tab = 'general') => set({ settingsTab: tab }),
  closeSettings: () => set({ settingsTab: null }),
  openAgentEditor: (agentEditor) => set({ agentEditor }),
  closeAgentEditor: () => set({ agentEditor: null }),
  openQueueEditor: (queueEditor) => set({ queueEditor }),
  closeQueueEditor: () => set({ queueEditor: null }),
  openAgentsMdEditor: (agentsMdEditor) => set({ agentsMdEditor }),
  closeAgentsMdEditor: () => set({ agentsMdEditor: null }),
  openMcpServerEditor: (mcpServerEditor) => set({ mcpServerEditor }),
  closeMcpServerEditor: () => set({ mcpServerEditor: null }),
  prefillComposer: (composerPrefill) => set({ composerPrefill }),
  clearComposerPrefill: () => set({ composerPrefill: null }),
  openSearch: () => set({ isSearchOpen: true }),
  closeSearch: () => set({ isSearchOpen: false }),
}));
