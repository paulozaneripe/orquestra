import type { CompletionKind } from '../config/notifications';
import { isFullyDone } from '../config/orchestration';
import type { ConversationSummary, CoreEvent, Message, Run } from '../core/types';

/** Um momento que pode avisar o usuário: o fim de uma resposta, de um agente da fila ou de todos eles. */
export interface Completion {
  kind: CompletionKind;
  conversationId: string;
  /** Quem terminou (nulo quando todos terminaram). */
  agentId: string | null;
  errorMessage: string | null;
}

/** O que a detecção lê do chat, antes de o evento ser aplicado. */
export interface CompletionContext {
  conversations: ConversationSummary[];
  messagesByConversation: Record<string, Message[]>;
  runsByConversation: Record<string, Run | null | undefined>;
}

/**
 * O momento que o evento do núcleo representa, se algum:
 * - chat livre: a resposta do Assistente concluída;
 * - fila: um agente conclui quando a execução passa para o próximo (o Revisor só depois do painel inteiro, o Publicador só
 *   com o MR confirmado); o último espera o fim da execução, que diz se todos terminaram (com a publicação) ou não;
 * - qualquer chat: uma resposta com erro.
 * Respostas canceladas não avisam.
 */
export function detectCompletion(event: CoreEvent, context: CompletionContext): Completion | null {
  switch (event.method) {
    case 'chat.done': {
      const { conversationId, messageId, finishReason } = event.params;
      const conversation = context.conversations.find((c) => c.id === conversationId);
      const message = context.messagesByConversation[conversationId]?.find((m) => m.id === messageId);
      const isFreeChat = conversation !== undefined && conversation.queueId === null && !message?.runId;
      if (finishReason === 'cancelled' || !isFreeChat) return null;
      return { kind: 'freeChatReplied', conversationId, agentId: conversation.agentId, errorMessage: null };
    }
    case 'chat.error': {
      const { conversationId, messageId, message } = event.params;
      const reply = context.messagesByConversation[conversationId]?.find((m) => m.id === messageId);
      const agentId = reply?.agentId ?? context.conversations.find((c) => c.id === conversationId)?.agentId ?? null;
      return { kind: 'agentFailed', conversationId, agentId, errorMessage: message };
    }
    case 'run.updated':
      return runCompletion(event.params.conversationId, context.runsByConversation[event.params.conversationId], event.params.run);
    default:
      return null;
  }
}

/** Agente concluído ou todos concluídos, pela passagem da execução em andamento para o estado novo. */
function runCompletion(conversationId: string, previous: Run | null | undefined, run: Run): Completion | null {
  if (!previous || previous.id !== run.id || previous.status !== 'running') return null;
  if (isFullyDone(run)) return { kind: 'runSucceeded', conversationId, agentId: null, errorMessage: null };
  const hasEveryoneActed = run.nextIndex >= run.agentIds.length;
  // O último agente: o aviso espera o fim da execução (abaixo), para não tocar junto com o de todos concluídos.
  if (hasEveryoneActed && run.status === 'running') return null;
  const hasMoved = run.nextIndex !== previous.nextIndex;
  const isLastAgentDone = previous.nextIndex >= previous.agentIds.length && (run.status === 'approved' || run.status === 'completed');
  if (isLastAgentDone) return agentSucceeded(conversationId, previous.agentIds[previous.agentIds.length - 1]);
  if (hasMoved) return agentSucceeded(conversationId, previous.agentIds[previous.nextIndex]);
  return null;
}

const agentSucceeded = (conversationId: string, agentId: string | undefined): Completion | null =>
  agentId ? { kind: 'agentSucceeded', conversationId, agentId, errorMessage: null } : null;
