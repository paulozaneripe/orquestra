import { useEffect, useRef } from 'react';

import { isWaitingForResponse, type QueuedMessagesHold } from '../config/queuedMessages';
import { markQueuedSendFailed, takeQueuedMessage, useQueuedMessages, type QueuedMessage } from '../stores/useQueuedMessagesStore';

interface QueuedMessageSenderOptions {
  paused: boolean;
  conversationId: string | null;
  hold: QueuedMessagesHold | null;
  /** Envia como o campo de mensagem envia (para quem a fila aponta na hora); `false` quando o núcleo recusa. */
  send: (message: QueuedMessage) => Promise<boolean>;
  /** Interrompe a resposta em andamento (o mesmo do botão de parar). */
  cancel: () => Promise<void>;
}

/**
 * Manda as mensagens da fila da conversa aberta, uma por resposta: a primeira sai quando nada a segura, e a pedida com
 * "Enviar agora" interrompe a resposta em andamento e sai assim que ela parar. Uma recusa do núcleo para a fila nela.
 */
export function useQueuedMessageSender({ conversationId, hold, send, cancel, paused }: QueuedMessageSenderOptions) {
  const queued = useQueuedMessages(conversationId);
  const isSending = useRef(false);
  const cancelledFor = useRef<string | null>(null);
  const sendRef = useRef(send);
  sendRef.current = send;
  const cancelRef = useRef(cancel);
  cancelRef.current = cancel;

  useEffect(() => {
    if (paused || !conversationId || queued.length === 0 || isSending.current) return;
    const sendNow = queued.find((message) => message.isSendNowRequested);
    if (sendNow && hold === 'busy') {
      if (cancelledFor.current !== sendNow.id) {
        cancelledFor.current = sendNow.id;
        void cancelRef.current();
      }
      return;
    }
    const first = queued[0];
    const next = sendNow ?? (hold === null && !first.hasFailed ? first : undefined);
    if (!next) return;
    isSending.current = true;
    void sendRef
      .current(next)
      .catch(() => false)
      .then((isSent) => {
        // Antes de mudar a fila: a mudança roda este efeito de novo, que precisa ver o envio terminado.
        isSending.current = false;
        cancelledFor.current = null;
        if (isSent) takeQueuedMessage(conversationId, next.id);
        else markQueuedSendFailed(conversationId, next.id);
      });
  }, [conversationId, queued, hold, paused]);

  return { queued, isWaitingForResponse: isWaitingForResponse(hold) };
}
