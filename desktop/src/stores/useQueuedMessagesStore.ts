import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { DraftAttachment } from '../hooks/useAttachmentDraft';

/** Mensagem escrita enquanto a IA trabalhava: sai quando a resposta termina, ou na hora com "Enviar agora". */
export interface QueuedMessage {
  id: string;
  text: string;
  /** Anexos já enviados ao núcleo (prontos), com a miniatura local. */
  attachments: DraftAttachment[];
  /** "Enviar agora" pedido: interrompe a resposta em andamento e sai assim que ela parar. */
  isSendNowRequested: boolean;
  /** Pedida como pedido novo (a fila do início); senão vai como o campo mandaria, para o agente interrompido. */
  isNewRequest: boolean;
  /** O núcleo recusou o envio: a fila para nela até o usuário mandar de novo, editar ou remover. */
  hasFailed: boolean;
}

interface QueuedMessagesState {
  /** Por conversa, na ordem de envio. Só na memória: fechar o app descarta a fila. */
  byConversation: Record<string, QueuedMessage[]>;
}

export const useQueuedMessagesStore = create<QueuedMessagesState>()(() => ({ byConversation: {} }));

const EMPTY: QueuedMessage[] = [];
let nextQueuedId = 0;

export const useQueuedMessages = (conversationId: string | null): QueuedMessage[] =>
  useQueuedMessagesStore((s) => (conversationId && s.byConversation[conversationId]) || EMPTY);

function update(conversationId: string, change: (list: QueuedMessage[]) => QueuedMessage[]) {
  useQueuedMessagesStore.setState((s) => {
    const list = change(s.byConversation[conversationId] ?? EMPTY);
    const byConversation = { ...s.byConversation };
    if (list.length > 0) byConversation[conversationId] = list;
    else delete byConversation[conversationId];
    return { byConversation };
  });
}

const patchQueued = (conversationId: string, id: string, patch: Partial<QueuedMessage>) =>
  update(conversationId, (list) => list.map((message) => (message.id === id ? { ...message, ...patch } : message)));

export function enqueueMessage(conversationId: string, text: string, attachments: DraftAttachment[]) {
  const message: QueuedMessage = {
    id: `queued-${++nextQueuedId}`,
    text,
    attachments,
    isSendNowRequested: false,
    isNewRequest: false,
    hasFailed: false,
  };
  update(conversationId, (list) => [...list, message]);
}

/** "Enviar agora": para o agente interrompido (o padrão) ou, com `isNewRequest`, como pedido novo, do início da fila. */
export const requestSendNow = (conversationId: string, id: string, isNewRequest = false) =>
  patchQueued(conversationId, id, { isSendNowRequested: true, isNewRequest, hasFailed: false });

export const markQueuedSendFailed = (conversationId: string, id: string) =>
  patchQueued(conversationId, id, { isSendNowRequested: false, hasFailed: true });

/** Tira a mensagem da fila (enviada ou de volta ao campo para editar); os anexos seguem com quem a tirou. */
export function takeQueuedMessage(conversationId: string, id: string): QueuedMessage | undefined {
  const message = useQueuedMessagesStore.getState().byConversation[conversationId]?.find((m) => m.id === id);
  if (message) update(conversationId, (list) => list.filter((m) => m.id !== id));
  return message;
}

function discardAttachments(message: QueuedMessage) {
  for (const attachment of message.attachments) {
    if (attachment.info) void coreClient.discardAttachment(attachment.info.id).catch(() => undefined);
    if (attachment.previewUrl) URL.revokeObjectURL(attachment.previewUrl);
  }
}

/** Remove sem enviar: os anexos saem do núcleo. */
export function discardQueuedMessage(conversationId: string, id: string) {
  const message = takeQueuedMessage(conversationId, id);
  if (message) discardAttachments(message);
}

/** Conversa apagada: a fila dela vai junto. */
export function discardConversationQueue(conversationId: string) {
  const list = useQueuedMessagesStore.getState().byConversation[conversationId] ?? EMPTY;
  list.forEach(discardAttachments);
  update(conversationId, () => EMPTY);
}
