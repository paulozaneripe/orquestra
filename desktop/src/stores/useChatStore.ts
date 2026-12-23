import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type {
  AttachmentInfo,
  BranchChoice,
  ConversationCursor,
  ChatProgress,
  ConversationSummary,
  CoreEvent,
  Message,
  OrchestrationQueue,
  RecoveryChoice,
  Run,
  SendMessageParams,
  SendReceipt,
} from '../core/types';
import { messages } from '../i18n';
import { errorMessage } from '../utils/errors';
import { answeredInChat, forgetDecisions, receiptFor, recordDecision } from './useDecisionHistory';
import { useCoreStore } from './useCoreStore';
import { discardConversationQueue } from './useQueuedMessagesStore';
import { useRunOverviewStore } from './useRunOverviewStore';
import { useSettingsStore } from './useSettingsStore';
import { useToolStore } from './useToolStore';
import { useUiStore } from './useUiStore';

/** Para onde vai a mensagem numa fila: um agente da execução parada (e como ela segue depois dele) ou, num pedido novo, a
 * parte da fila que o atende. Vazio: como a fila mandaria. */
export type MessageTarget = Pick<
  SendMessageParams,
  'resumeAgentId' | 'afterRecipient' | 'scope' | 'readOnly' | 'routing' | 'directMention'
>;

interface ChatState {
  /** Conversas carregadas na barra lateral (mais recentes primeiro). */
  conversations: ConversationSummary[];
  /** Onde a próxima página começa; nulo = todas carregadas. */
  nextConversationsCursor: ConversationCursor | null;
  isLoadingMoreConversations: boolean;
  activeConversationId: string | null;
  /** Fila do próximo chat novo; nulo = chat livre. */
  newChatQueueId: string | null;
  messagesByConversation: Record<string, Message[]>;
  /** Conversas abertas com mensagens anteriores ainda não carregadas (vêm ao rolar para cima). */
  olderMessagesByConversation: Record<string, OlderMessagesState>;
  /** conversationId -> id da mensagem do assistente em streaming (chat livre). */
  streamingByConversation: Record<string, string>;
  /** conversationId -> execução mais recente da fila (chat de fila). */
  runsByConversation: Record<string, Run>;
  /** messageId -> andamento da resposta em curso (a linha de status embaixo dela); sai quando a resposta termina. */
  progressByMessage: Record<string, ChatProgress>;
  /** Conversa com uma decisão sobre a execução em andamento (plano ou entrega): os botões esperam a resposta do núcleo. */
  decidingRunConversationId: string | null;
  lastError: string | null;
  loadConversations: () => Promise<void>;
  loadMoreConversations: () => Promise<void>;
  renameConversation: (conversationId: string, title: string) => Promise<void>;
  openConversation: (conversationId: string) => Promise<void>;
  loadOlderMessages: (conversationId: string) => Promise<void>;
  /** Novo chat sem orquestração. */
  startFreeChat: () => void;
  /** Chat livre novo com o pedido de uma fila já começado na caixa de mensagem: o usuário descreve e a IA monta a fila. */
  describeQueueInFreeChat: () => void;
  /** Novo chat com a fila de orquestração indicada. */
  startQueueChat: (queueId: string) => void;
  /** Volta ao chat livre se a fila do próximo chat foi excluída. */
  ensureExistingQueue: (queues: OrchestrationQueue[]) => void;
  /** Devolve false se o núcleo recusou (o erro fica em lastError e o compositor mantém o rascunho). */
  /**
   * `resumeAgentId`: chat de fila com a execução parada, o agente que recebe a mensagem (a execução retoma nele); depois
   * dele, `afterRecipient` (seguir a fila ou voltar a onde ela estava).
   */
  sendMessage: (content: string, attachments?: AttachmentInfo[], target?: MessageTarget) => Promise<boolean>;
  /** Para a resposta da conversa aberta; `false` se não havia nenhuma. A execução ainda leva um instante para terminar. */
  cancelActive: () => Promise<boolean>;
  /** Aprova o plano da conversa aberta com as branches escolhidas: a fila segue do agente depois do Planejador. */
  approvePlan: (choices: BranchChoice[]) => Promise<void>;
  /** Descarta o plano da conversa aberta sem a fila seguir. */
  discardPlan: () => Promise<void>;
  /** Encerra a execução parada à espera da resposta sobre um bloqueio. */
  dismissBlocker: () => Promise<void>;
  /** Aprova o resultado (a mensagem `messageId`) que a fila da conversa aberta espera: ela segue do agente seguinte. */
  approveStep: (messageId: string) => Promise<void>;
  /** Encerra a execução parada à espera da aprovação de um resultado. */
  discardStep: () => Promise<void>;
  /** Decide o problema que a fila da conversa aberta espera: mandar a um agente (o sugerido ou outro) ou encerrar. */
  resolveRecovery: (choice: RecoveryChoice) => Promise<void>;
  /** "Continuar" depois de uma falha: o agente que falhou atua de novo. */
  resumeRun: () => Promise<void>;
  /** Commit, push e MR do trabalho aprovado, pelo Desenvolvedor da fila. */
  deliver: () => Promise<void>;
  deleteConversation: (conversationId: string) => Promise<void>;
  applyCoreEvent: (event: CoreEvent) => void;
  /** O núcleo reiniciou: respostas e execuções em andamento foram encerradas por ele; recarrega a conversa aberta. */
  reloadAfterCoreRestart: () => Promise<void>;
  clearError: () => void;
}

interface OlderMessagesState {
  hasOlder: boolean;
  isLoading: boolean;
}

function sortByRecent(list: ConversationSummary[]) {
  return [...list].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
}

/** Insere ou substitui pelo id, mantendo a ordem por recência (eventos e páginas podem trazer a mesma conversa). */
function mergeSummaries(current: ConversationSummary[], incoming: ConversationSummary[]) {
  const ids = new Set(incoming.map((c) => c.id));
  return sortByRecent([...incoming, ...current.filter((c) => !ids.has(c.id))]);
}

function upsertMessage(messages: Message[], message: Message): Message[] {
  const index = messages.findIndex((m) => m.id === message.id);
  if (index === -1) return [...messages, message];
  const copy = [...messages];
  copy[index] = { ...message, content: copy[index].content || message.content };
  return copy;
}

function emptyAssistantMessage(id: string, providerId: string | null, model: string | null): Message {
  return {
    id,
    role: 'assistant',
    content: '',
    status: 'streaming',
    providerId,
    model,
    createdAt: new Date().toISOString(),
    attachments: [],
  };
}

function updateMessage(
  state: ChatState,
  conversationId: string,
  messageId: string,
  change: (message: Message) => Message,
): Partial<ChatState> {
  const messages = state.messagesByConversation[conversationId] ?? [];
  const exists = messages.some((m) => m.id === messageId);
  // Eventos podem chegar antes da resposta do chat.send: cria a mensagem do assistente sob demanda.
  const base = exists ? messages : [...messages, emptyAssistantMessage(messageId, null, null)];
  return {
    messagesByConversation: { ...state.messagesByConversation, [conversationId]: base.map((m) => (m.id === messageId ? change(m) : m)) },
  };
}

/**
 * Mensagens lidas do núcleo somadas às que chegaram por evento durante a leitura: o evento traz o texto mais recente de
 * uma resposta em andamento (o banco só guarda o texto ao fim).
 */
function mergeLoadedMessages(loaded: Message[], fromEvents: Message[]): Message[] {
  const merged = [...loaded];
  for (const message of fromEvents) {
    const index = merged.findIndex((m) => m.id === message.id);
    if (index === -1) merged.push(message);
    else if (message.content.length >= merged[index].content.length) merged[index] = message;
  }
  return merged;
}

const COMPLETE_HISTORY: OlderMessagesState = { hasOlder: false, isLoading: false };

function withoutKey<T>(record: Record<string, T>, key: string): Record<string, T> {
  const { [key]: _removed, ...rest } = record;
  return rest;
}

/** Só a resposta que terminou deixa de estar em andamento (um evento atrasado de outra não apaga a atual). */
function withoutStreaming(streaming: Record<string, string>, conversationId: string, messageId: string) {
  return streaming[conversationId] === messageId ? withoutKey(streaming, conversationId) : streaming;
}

export const useChatStore = create<ChatState>()((set, get) => {
  /**
   * Decisão do usuário sobre a execução da conversa aberta (aprovar ou descartar o plano, entregar). O estado da execução
   * chega por run.updated (fonte da verdade): o retorno da chamada não é aplicado, porque a execução pode ter andado antes.
   */
  const decideRun = async (action: Parameters<typeof receiptFor>[1], decide: (conversationId: string) => Promise<Run>) => {
    const conversationId = get().activeConversationId;
    if (!conversationId || get().decidingRunConversationId) return;
    const run = selectActiveRun(get());
    const anchor = run?.awaitingStep?.messageId ?? run?.pendingRecovery?.messageId ?? selectActiveMessages(get()).at(-1)?.id;
    const turn = receiptFor(run, action);
    set({ decidingRunConversationId: conversationId });
    try {
      await decide(conversationId);
      if (anchor) recordDecision(conversationId, anchor, turn);
    } catch (error) {
      set({ lastError: errorMessage(error) });
    } finally {
      set({ decidingRunConversationId: null });
    }
  };

  return {
    conversations: [],
    nextConversationsCursor: null,
    isLoadingMoreConversations: false,
    activeConversationId: null,
    newChatQueueId: null,
    messagesByConversation: {},
    olderMessagesByConversation: {},
    streamingByConversation: {},
    progressByMessage: {},
    runsByConversation: {},
    decidingRunConversationId: null,
    lastError: null,

    loadConversations: async () => {
      const page = await coreClient.listConversations();
      set({ conversations: page.items, nextConversationsCursor: page.nextCursor });
    },

    loadMoreConversations: async () => {
      const { nextConversationsCursor: cursor, isLoadingMoreConversations } = get();
      if (!cursor || isLoadingMoreConversations) return;
      set({ isLoadingMoreConversations: true });
      try {
        const page = await coreClient.listConversations(cursor);
        set((s) => ({ conversations: mergeSummaries(s.conversations, page.items), nextConversationsCursor: page.nextCursor }));
      } finally {
        set({ isLoadingMoreConversations: false });
      }
    },

    // O núcleo publica conversation.updated com o novo título; a lista se atualiza pelo evento.
    renameConversation: async (conversationId, title) => {
      await coreClient.renameConversation(conversationId, title);
    },

    openConversation: async (conversationId) => {
      useUiStore.getState().showChat();
      set({ activeConversationId: conversationId });
      const adoptSelection = (summary: ConversationSummary) =>
        useSettingsStore.getState().adoptConversationSelection(summary, useCoreStore.getState().providers);
      const known = get().conversations.find((c) => c.id === conversationId);
      if (known) adoptSelection(known);
      // Já carregada (o marcador é o estado das mensagens anteriores). Eventos de uma conversa não carregada só trazem
      // as respostas novas: elas se juntam ao histórico lido abaixo.
      if (get().olderMessagesByConversation[conversationId]) return;
      const conversation = await coreClient.getConversation(conversationId);
      if (!known) adoptSelection(conversation);
      // Aberta pela busca, pode ser uma conversa antiga que a barra lateral ainda não carregou.
      const { messages, hasOlderMessages, toolCalls, run, createdAt: _createdAt, titleSource: _titleSource, ...summary } = conversation;
      useToolStore.getState().loadCalls(toolCalls);
      set((s) => ({
        messagesByConversation: {
          ...s.messagesByConversation,
          [conversationId]: mergeLoadedMessages(messages, s.messagesByConversation[conversationId] ?? []),
        },
        // Um run.updated pode ter chegado durante a leitura: o do evento é o mais novo.
        runsByConversation:
          run && !s.runsByConversation[conversationId] ? { ...s.runsByConversation, [conversationId]: run } : s.runsByConversation,
        olderMessagesByConversation: {
          ...s.olderMessagesByConversation,
          [conversationId]: { hasOlder: hasOlderMessages, isLoading: false },
        },
        conversations: mergeSummaries(s.conversations, [summary]),
      }));
    },

    loadOlderMessages: async (conversationId) => {
      const older = get().olderMessagesByConversation[conversationId];
      const oldest = get().messagesByConversation[conversationId]?.[0];
      if (!older?.hasOlder || older.isLoading || !oldest) return;
      const setOlder = (state: OlderMessagesState) =>
        set((s) => ({ olderMessagesByConversation: { ...s.olderMessagesByConversation, [conversationId]: state } }));
      setOlder({ hasOlder: true, isLoading: true });
      try {
        const page = await coreClient.olderMessages(conversationId, oldest.id);
        useToolStore.getState().loadCalls(page.toolCalls);
        set((s) => {
          const current = s.messagesByConversation[conversationId] ?? [];
          const known = new Set(current.map((m) => m.id));
          return {
            messagesByConversation: {
              ...s.messagesByConversation,
              [conversationId]: [...page.messages.filter((m) => !known.has(m.id)), ...current],
            },
            olderMessagesByConversation: {
              ...s.olderMessagesByConversation,
              [conversationId]: { hasOlder: page.hasOlderMessages, isLoading: false },
            },
          };
        });
      } catch (error) {
        setOlder({ hasOlder: true, isLoading: false });
        set({ lastError: errorMessage(error) });
      }
    },

    startFreeChat: () => {
      useUiStore.getState().showChat();
      set({ activeConversationId: null, newChatQueueId: null });
      useSettingsStore.getState().applyFreeChatSelection(useCoreStore.getState().providers);
    },

    describeQueueInFreeChat: () => {
      get().startFreeChat();
      useUiStore.getState().prefillComposer(messages().runs.queueEditor.describePrompt);
    },

    startQueueChat: (queueId) => {
      useUiStore.getState().showChat();
      set({ activeConversationId: null, newChatQueueId: queueId });
    },

    ensureExistingQueue: (queues) => {
      const { newChatQueueId } = get();
      if (newChatQueueId && !queues.some((q) => q.id === newChatQueueId)) set({ newChatQueueId: null });
    },

    sendMessage: async (content, attachments = [], target = {}) => {
      const text = content.trim();
      if (!text && attachments.length === 0) return false;
      const { providerId, model, effort, permissionMode, orchestration } = useSettingsStore.getState();
      const conversationId = get().activeConversationId ?? undefined;
      // Conversa existente já tem a sua fila; o núcleo só usa queueId ao criar uma.
      const queueId = conversationId ? null : get().newChatQueueId;

      const previous = selectActiveRun(get());
      const answered = answeredInChat(previous);
      const anchor = previous?.awaitingStep?.messageId ?? previous?.pendingRecovery?.messageId ?? selectActiveMessages(get()).at(-1)?.id;
      let receipt: SendReceipt;
      try {
        const attachmentIds = attachments.map((a) => a.id);
        receipt = await coreClient.sendMessage({
          conversationId,
          queueId,
          providerId,
          model,
          content: text,
          attachmentIds,
          effort,
          permissionMode,
          // No chat de fila, quem decide quando algo dá errado é o LLM do Orquestrador das Configurações.
          orchestrator: { model: orchestration.routerModel, effort: orchestration.routerEffort },
          ...target,
        });
      } catch (error) {
        set({ lastError: errorMessage(error) });
        return false;
      }

      if (answered && anchor && conversationId === receipt.conversationId) recordDecision(conversationId, anchor, answered);
      const userMessage: Message = {
        id: receipt.userMessageId,
        role: 'user',
        content: text,
        status: 'complete',
        providerId: null,
        model: null,
        createdAt: new Date().toISOString(),
        attachments,
        routing: target.routing ?? null,
      };
      // Conversa nova já nasce com o histórico completo.
      const loadedMarker = (s: ChatState) =>
        s.olderMessagesByConversation[receipt.conversationId]
          ? s.olderMessagesByConversation
          : { ...s.olderMessagesByConversation, [receipt.conversationId]: COMPLETE_HISTORY };
      // Chat de fila: as respostas dos agentes chegam por message.created e o andamento por run.updated.
      if (receipt.assistantMessageId === null) {
        set((s) => ({
          activeConversationId: receipt.conversationId,
          olderMessagesByConversation: loadedMarker(s),
          messagesByConversation: {
            ...s.messagesByConversation,
            [receipt.conversationId]: upsertMessage(s.messagesByConversation[receipt.conversationId] ?? [], userMessage),
          },
        }));
        return true;
      }
      const assistantMessage = emptyAssistantMessage(receipt.assistantMessageId, providerId, model);

      set((s) => {
        const current = s.messagesByConversation[receipt.conversationId] ?? [];
        const withUser = upsertMessage(
          current.filter((m) => m.id !== assistantMessage.id),
          userMessage,
        );
        const streamed = current.find((m) => m.id === assistantMessage.id);
        const assistant = streamed ? { ...streamed, providerId, model } : assistantMessage;
        const isStillStreaming = assistant.status === 'streaming';
        return {
          activeConversationId: receipt.conversationId,
          olderMessagesByConversation: loadedMarker(s),
          messagesByConversation: { ...s.messagesByConversation, [receipt.conversationId]: [...withUser, assistant] },
          streamingByConversation: isStillStreaming
            ? { ...s.streamingByConversation, [receipt.conversationId]: assistant.id }
            : s.streamingByConversation,
        };
      });
      return true;
    },

    cancelActive: async () => {
      const conversationId = get().activeConversationId;
      return conversationId ? (await coreClient.cancel(conversationId)).ok : false;
    },

    approvePlan: (choices) => decideRun('approvePlan', (conversationId) => coreClient.approvePlan(conversationId, choices)),
    discardPlan: () => decideRun('discardPlan', coreClient.discardPlan),
    dismissBlocker: () => decideRun('dismiss', coreClient.dismissBlocker),
    approveStep: (messageId) => decideRun('approveStep', (conversationId) => coreClient.approveStep(conversationId, messageId)),
    discardStep: () => decideRun('discardStep', coreClient.discardStep),
    resolveRecovery: (choice) => decideRun(choice, (conversationId) => coreClient.resolveRecovery(conversationId, choice)),
    resumeRun: () => decideRun('resume', coreClient.resumeRun),
    deliver: () => decideRun('deliver', coreClient.deliver),

    deleteConversation: async (conversationId) => {
      await coreClient.deleteConversation(conversationId);
      forgetDecisions(conversationId);
      discardConversationQueue(conversationId);
      set((s) => ({
        conversations: s.conversations.filter((c) => c.id !== conversationId),
        messagesByConversation: withoutKey(s.messagesByConversation, conversationId),
        olderMessagesByConversation: withoutKey(s.olderMessagesByConversation, conversationId),
        streamingByConversation: withoutKey(s.streamingByConversation, conversationId),
        runsByConversation: withoutKey(s.runsByConversation, conversationId),
        activeConversationId: s.activeConversationId === conversationId ? null : s.activeConversationId,
      }));
      useRunOverviewStore.getState().scheduleRefresh();
    },

    applyCoreEvent: (event) => {
      switch (event.method) {
        case 'conversation.updated': {
          const summary = event.params;
          set((s) => ({ conversations: mergeSummaries(s.conversations, [summary]) }));
          return;
        }
        case 'message.created': {
          const { conversationId, message } = event.params;
          set((s) => ({
            messagesByConversation: {
              ...s.messagesByConversation,
              [conversationId]: upsertMessage(s.messagesByConversation[conversationId] ?? [], message),
            },
          }));
          return;
        }
        case 'run.updated': {
          const { conversationId, run } = event.params;
          set((s) => ({ runsByConversation: { ...s.runsByConversation, [conversationId]: run } }));
          return;
        }
        case 'chat.delta': {
          const { conversationId, messageId, delta } = event.params;
          set((s) => updateMessage(s, conversationId, messageId, (m) => ({ ...m, content: m.content + delta })));
          return;
        }
        case 'chat.progress': {
          const { messageId, activity, outputTokens } = event.params;
          set((s) => ({ progressByMessage: { ...s.progressByMessage, [messageId]: { activity, outputTokens } } }));
          return;
        }
        case 'chat.done': {
          const { conversationId, messageId, finishReason, verdict = null, contextTokens = null } = event.params;
          const status = finishReason === 'cancelled' ? 'cancelled' : 'complete';
          const isTruncated = finishReason === 'length';
          set((s) => ({
            ...updateMessage(s, conversationId, messageId, (m) => ({ ...m, status, isTruncated, verdict, contextTokens })),
            streamingByConversation: withoutStreaming(s.streamingByConversation, conversationId, messageId),
            progressByMessage: withoutKey(s.progressByMessage, messageId),
          }));
          return;
        }
        case 'chat.error': {
          const { conversationId, messageId, message } = event.params;
          set((s) => ({
            ...updateMessage(s, conversationId, messageId, (m) => ({ ...m, status: 'error', errorMessage: message })),
            streamingByConversation: withoutStreaming(s.streamingByConversation, conversationId, messageId),
            progressByMessage: withoutKey(s.progressByMessage, messageId),
          }));
        }
      }
    },

    reloadAfterCoreRestart: async () => {
      set({
        messagesByConversation: {},
        olderMessagesByConversation: {},
        streamingByConversation: {},
        runsByConversation: {},
        progressByMessage: {},
      });
      const conversationId = get().activeConversationId;
      if (conversationId) await get().openConversation(conversationId);
    },

    clearError: () => set({ lastError: null }),
  };
});

const NO_MESSAGES: Message[] = [];

export const selectActiveMessages = (s: ChatState): Message[] =>
  (s.activeConversationId && s.messagesByConversation[s.activeConversationId]) || NO_MESSAGES;

/** Fila do chat em tela: a da conversa aberta ou a escolhida para o próximo chat (nulo = chat livre). */
export const selectCurrentQueueId = (s: ChatState): string | null => {
  if (!s.activeConversationId) return s.newChatQueueId;
  return s.conversations.find((c) => c.id === s.activeConversationId)?.queueId ?? null;
};

const NO_OLDER_MESSAGES: OlderMessagesState = { hasOlder: false, isLoading: false };

export const selectActiveOlderMessages = (s: ChatState): OlderMessagesState =>
  (s.activeConversationId && s.olderMessagesByConversation[s.activeConversationId]) || NO_OLDER_MESSAGES;

/** Execução da fila na conversa aberta; nula no chat livre ou antes do primeiro pedido. */
export const selectActiveRun = (s: ChatState): Run | null =>
  (s.activeConversationId && s.runsByConversation[s.activeConversationId]) || null;

/** Algo respondendo na conversa aberta: a resposta do chat livre ou a execução da fila andando. */
export const selectIsActiveStreaming = (s: ChatState): boolean =>
  Boolean(s.activeConversationId && s.streamingByConversation[s.activeConversationId]) || selectActiveRun(s)?.status === 'running';
