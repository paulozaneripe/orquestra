import { useCallback, useEffect, useRef, useState } from 'react';

import { routeTargetOf, waitsForStart, WHOLE_QUEUE_CHOICE } from '../config/routing';
import { coreClient } from '../core/coreClient';
import type { AttachmentInfo, Message, ResumeOption, RouteChoice, RouteOption } from '../core/types';
import type { MessageTarget } from '../stores/useChatStore';
import { selectActiveMessages, useChatStore } from '../stores/useChatStore';
import { useSettingsStore } from '../stores/useSettingsStore';
import { errorMessage } from '../utils/errors';

/** Um pedido à espera da escolha automática: o texto, os anexos e o que fazer quando ele sai ou volta ao campo. */
export interface RoutedRequest {
  content: string;
  attachments: AttachmentInfo[];
  /** Um agente chamado com @: quem atende já está decidido, e isto vale se o texto não disser o que vem depois. */
  mentionDefault?: RouteChoice;
  /** A mensagem foi enviada. */
  onSent: () => void;
  /** Cancelado (ou o envio depois de um cartão falhou): o texto e os anexos voltam ao campo. */
  onReturn: () => void;
  /** O envio direto (sem cartão) falhou: quem pediu decide (o campo devolve o texto; a fila de mensagens a segura). */
  onSendFailed: () => void;
}

/** Onde a escolha está: perguntando ao LLM, esperando uma resposta à pergunta, o Começar ou uma decisão depois do erro. */
export type AutoRoutingFlow =
  | { phase: 'routing' }
  | { phase: 'clarify'; question: string; options: RouteOption[] }
  | { phase: 'confirm'; choice: RouteChoice; reason: string }
  | { phase: 'failed'; error: string };

interface AutoRoutingOptions {
  conversationId: string | null;
  /** Fila do chat novo (sem conversa ainda). */
  queueId: string | null;
  /** Com quem a execução parada pode continuar. */
  resume: ResumeOption[];
  send: (content: string, attachments: AttachmentInfo[], target: MessageTarget) => Promise<boolean>;
}

let lastRequestNumber = 0;

/**
 * A escolha automática: pergunta ao LLM do Orquestrador quem atende o pedido e o envia com a escolha. Uma
 * pergunta (pedido ambíguo), o Começar (no modo "Perguntar sempre") ou um erro param num cartão: nada
 * começa até o usuário decidir. Trocar de conversa cancela a escolha e devolve o texto ao campo.
 */
export function useAutoRouting({ conversationId, queueId, resume, send }: AutoRoutingOptions) {
  const [flow, setFlow] = useState<AutoRoutingFlow | null>(null);
  // O balão é local até o núcleo aceitar o envio. Só o recibo entra no histórico da conversa.
  const [preview, setPreview] = useState<{
    message: Message;
    conversationId: string | null;
    queueId: string | null;
    lastId?: string;
  } | null>(null);
  const pendingRef = useRef<RoutedRequest | null>(null);
  const requestIdRef = useRef<string | null>(null);
  const latest = useRef({ conversationId, queueId, resume, send });
  latest.current = { conversationId, queueId, resume, send };

  const finish = useCallback((sending = false) => {
    pendingRef.current = null;
    requestIdRef.current = null;
    setFlow(null);
    if (!sending) setPreview(null);
  }, []);

  const dispatch = useCallback(
    async (pending: RoutedRequest, target: MessageTarget) => {
      finish(true);
      if (target.routing) setPreview((current) => current && { ...current, message: { ...current.message, routing: target.routing } });
      try {
        return await latest.current.send(pending.content, pending.attachments, target);
      } finally {
        if (!pendingRef.current) setPreview(null);
      }
    },
    [finish],
  );

  /** Envia o pedido pendente com a escolha (o motivo a registra na mensagem; à mão, não há); falhou, ele volta ao campo. */
  const sendWith = useCallback(
    async (choice: RouteChoice, reason?: string) => {
      const pending = pendingRef.current;
      if (!pending) return;
      const isSent = await dispatch(pending, routeTargetOf(choice, reason === undefined ? undefined : { choice, reason }));
      if (isSent) pending.onSent();
      else pending.onReturn();
    },
    [dispatch],
  );

  /** Pergunta ao LLM do Orquestrador. Devolve se a mensagem saiu (ou ficou num cartão, que passa a cuidar dela). */
  const ask = useCallback(async (): Promise<boolean> => {
    const pending = pendingRef.current;
    if (!pending) return false;
    const requestId = `route-${Date.now()}-${++lastRequestNumber}`;
    requestIdRef.current = requestId;
    setFlow({ phase: 'routing' });
    const { conversationId, queueId, resume } = latest.current;
    const { routerModel, routerEffort } = useSettingsStore.getState().orchestration;
    try {
      const decision = await coreClient.route({
        requestId,
        conversationId: conversationId ?? undefined,
        queueId: conversationId ? null : queueId,
        content: pending.content,
        resume,
        mentionDefault: pending.mentionDefault,
        model: routerModel,
        effort: routerEffort,
      });
      // Cancelada (ou outra escolha começou) enquanto o LLM pensava: a resposta não vale mais.
      if (requestIdRef.current !== requestId) return true;
      if (decision.decision === 'clarify') {
        setFlow({ phase: 'clarify', question: decision.question, options: decision.options });
        return true;
      }
      if (waitsForStart(decision.choice, useSettingsStore.getState().permissionMode)) {
        const routing = { choice: decision.choice, reason: decision.reason };
        setPreview((current) => current && { ...current, message: { ...current.message, routing } });
        setFlow({ phase: 'confirm', choice: decision.choice, reason: decision.reason });
        return true;
      }
      const isSent = await dispatch(pending, routeTargetOf(decision.choice, { choice: decision.choice, reason: decision.reason }));
      if (isSent) pending.onSent();
      else pending.onSendFailed();
      return isSent;
    } catch (error) {
      if (requestIdRef.current !== requestId) return true;
      setFlow({ phase: 'failed', error: errorMessage(error) });
      return true;
    }
  }, [dispatch]);

  const start = useCallback(
    (request: RoutedRequest) => {
      pendingRef.current = request;
      setPreview({
        conversationId: latest.current.conversationId,
        queueId: latest.current.queueId,
        lastId: selectActiveMessages(useChatStore.getState()).at(-1)?.id,
        message: {
          id: 'pending-route',
          role: 'user',
          content: request.content.trim(),
          attachments: request.attachments,
          status: 'complete',
          providerId: null,
          model: null,
          createdAt: new Date().toISOString(),
          routing: null,
        },
      });
      return ask();
    },
    [ask],
  );

  /** Cancelar: a escolha em andamento para e o texto volta ao campo. */
  const cancel = useCallback(() => {
    const pending = pendingRef.current;
    const requestId = requestIdRef.current;
    if (requestId) void coreClient.cancelRoute(requestId).catch(() => undefined);
    finish();
    pending?.onReturn();
  }, [finish]);

  // Outra conversa: a escolha desta não vale lá.
  useEffect(() => cancel, [conversationId, queueId, cancel]);

  return {
    flow,
    preview: preview?.conversationId === conversationId && preview.queueId === queueId ? preview : null,
    start,
    cancel,
    retry: () => void ask(),
    /** Depois do erro, sem perguntar de novo: a fila inteira, do início. */
    sendToWholeQueue: () => void sendWith(WHOLE_QUEUE_CHOICE),
    choose: (option: RouteOption) => void sendWith(option.choice, option.label),
    confirm: () => {
      if (flow?.phase === 'confirm') void sendWith(flow.choice, flow.reason);
    },
  };
}
