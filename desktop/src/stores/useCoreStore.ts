import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type {
  AgentDraft,
  AgentProfile,
  AppInfo,
  BuiltInSettings,
  CoreStatus,
  EffortScaleLevel,
  ModelRef,
  ModelSource,
  OrchestrationQueue,
  OrderProblem,
  ProviderInfo,
  QueueDraft,
  QueueFlow,
  SystemInfo,
} from '../core/types';
import { errorMessage } from '../utils/errors';
import { useChatStore } from './useChatStore';
import { useSettingsStore } from './useSettingsStore';

interface CoreState {
  status: CoreStatus;
  systemInfo: SystemInfo | null;
  appInfo: AppInfo | null;
  providers: ProviderInfo[];
  /** Níveis de esforço do menor para o maior, vindos do núcleo: ordem, nomes e cores do seletor. */
  effortScale: EffortScaleLevel[];
  agents: AgentProfile[];
  /** LLM e esforço globais, usados pelos agentes sem um específico; nulo até o usuário escolher. */
  globalModel: ModelRef | null;
  /** A fila padrão primeiro, depois as personalizadas. */
  queues: OrchestrationQueue[];
  loadCatalog: () => Promise<void>;
  /** Provedores atualizados pelo núcleo (conta verificada ou modelos lidos da CLI). */
  applyProviders: (providers: ProviderInfo[]) => void;
  /** Relê a escala de esforço: uma CLI pode ter informado níveis novos. */
  reloadEffortScale: () => Promise<void>;
  /** Relê os agentes: os LLMs que cada um mostra dependem dos modelos do catálogo. */
  reloadAgents: () => Promise<void>;
  reloadQueues: () => Promise<void>;
  createAgent: (draft: AgentDraft) => Promise<void>;
  updateAgent: (id: string, draft: AgentDraft) => Promise<void>;
  configureBuiltInAgent: (id: string, settings: BuiltInSettings) => Promise<void>;
  /** Troca só o LLM do agente (global ou específico), padrão ou personalizado, mantendo o resto dele. */
  setAgentModelChoice: (agent: AgentProfile, modelSource: ModelSource, models: ModelRef[]) => Promise<void>;
  setGlobalModel: (model: ModelRef | null) => Promise<void>;
  deleteAgent: (id: string) => Promise<void>;
  /** Mensagem do núcleo quando a ordem não faz sentido; nulo quando está válida. */
  /** O problema na ordem da fila (com o agente, para destacar a linha dele); nulo quando ela está boa. */
  validateQueueOrder: (agentIds: string[]) => Promise<OrderProblem | null>;
  createQueue: (draft: QueueDraft) => Promise<void>;
  updateQueue: (id: string, draft: QueueDraft) => Promise<void>;
  setQueueFlow: (id: string, flow: QueueFlow) => Promise<void>;
  deleteQueue: (id: string) => Promise<void>;
  setStatus: (status: CoreStatus) => void;
}

/** Atualiza as filas e garante que o próximo chat não aponta para uma fila excluída. */
function applyQueues(set: (state: Partial<CoreState>) => void, queues: OrchestrationQueue[]) {
  set({ queues });
  useChatStore.getState().ensureExistingQueue(queues);
}

export const useCoreStore = create<CoreState>()((set, get) => ({
  status: 'connecting',
  systemInfo: null,
  appInfo: null,
  providers: [],
  effortScale: [],
  agents: [],
  globalModel: null,
  queues: [],
  setStatus: (status) => set({ status }),
  loadCatalog: async () => {
    const [systemInfo, providers, effortScale, agents, globalModel, queues, appInfo] = await Promise.all([
      coreClient.systemInfo(),
      coreClient.listProviders(),
      coreClient.effortScale(),
      coreClient.listAgents(),
      coreClient.getGlobalModel(),
      coreClient.listQueues(),
      coreClient.getAppInfo(),
    ]);
    set({ systemInfo, effortScale, agents, globalModel, appInfo });
    applyQueues(set, queues);
    useCoreStore.getState().applyProviders(providers);
  },
  applyProviders: (providers) => {
    set({ providers });
    // Sem conversa aberta é um chat novo: ele começa no modelo do chat livre (a conta dele pode ter acabado de ficar pronta).
    const settings = useSettingsStore.getState();
    if (useChatStore.getState().activeConversationId === null) settings.applyFreeChatSelection(providers);
    else settings.ensureUsableSelection(providers);
  },
  reloadEffortScale: async () => set({ effortScale: await coreClient.effortScale() }),
  reloadAgents: async () => set({ agents: await coreClient.listAgents() }),
  reloadQueues: async () => applyQueues(set, await coreClient.listQueues()),
  createAgent: async (draft) => set({ agents: await coreClient.createAgent(draft) }),
  updateAgent: async (id, draft) => set({ agents: await coreClient.updateAgent(id, draft) }),
  configureBuiltInAgent: async (id, settings) => set({ agents: await coreClient.configureBuiltInAgent(id, settings) }),
  setAgentModelChoice: async (agent, modelSource, models) => {
    const { configureBuiltInAgent, updateAgent } = get();
    if (agent.isBuiltIn) return configureBuiltInAgent(agent.id, { modelSource, models, extraInstructions: agent.extraInstructions ?? '' });
    // Mudar só o LLM mantém o resto do agente, a fase inclusive.
    const { name, description, systemPrompt, appearance, phase = 'free' } = agent;
    return updateAgent(agent.id, { name, description, systemPrompt, appearance, modelSource, models, phase });
  },
  setGlobalModel: async (model) => set({ agents: await coreClient.setGlobalModel(model), globalModel: model }),
  deleteAgent: async (id) => set({ agents: await coreClient.deleteAgent(id) }),
  validateQueueOrder: async (agentIds) => {
    try {
      return await coreClient.validateQueueOrder(agentIds);
    } catch (error) {
      return { agentId: null, message: errorMessage(error) };
    }
  },
  createQueue: async (draft) => applyQueues(set, await coreClient.createQueue(draft)),
  updateQueue: async (id, draft) => applyQueues(set, await coreClient.updateQueue(id, draft)),
  setQueueFlow: async (id, flow) => applyQueues(set, await coreClient.setQueueFlow(id, flow)),
  deleteQueue: async (id) => {
    applyQueues(set, await coreClient.deleteQueue(id));
    // O núcleo passou as conversas da fila excluída para a fila Padrão: a lista precisa saber.
    await useChatStore.getState().loadConversations();
  },
}));

export function findProvider(providers: ProviderInfo[], providerId: string | null | undefined) {
  return providers.find((p) => p.id === providerId);
}

export function findModelName(providers: ProviderInfo[], providerId: string | null, modelId: string | null) {
  return findProvider(providers, providerId)?.models.find((m) => m.id === modelId)?.name ?? modelId ?? '';
}
