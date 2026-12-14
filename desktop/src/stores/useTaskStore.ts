import { coreClient } from '../core/coreClient';
import { createConversationResourceStore } from './conversationResource';

/** Aba Tarefa: a tarefa do YouTrack da conversa, como a última leitura trouxe. */
export const useTaskStore = createConversationResourceStore((conversationId) => coreClient.findTask(conversationId));
