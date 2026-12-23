import { useCallback, useEffect, useRef, useState } from 'react';

import { routeTargetOf, waitsForStart, WHOLE_QUEUE_CHOICE } from '../config/routing';
import { coreClient } from '../core/coreClient';
import type { AttachmentInfo, Message, ResumeOption, RouteChoice, RouteOption, RouteTurn } from '../core/types';
import type { MessageTarget } from '../stores/useChatStore';
import { selectActiveMessages, useChatStore } from '../stores/useChatStore';
import { useSettingsStore } from '../stores/useSettingsStore';
import { messages } from '../i18n';
import { errorMessage } from '../utils/errors';

/** Um pedido à espera da escolha automática: o texto, os anexos e o que fazer quando ele sai ou volta ao campo. */
export interface RoutedRequest {
  content: string;
  turns?: RouteTurn[];
  attachments: AttachmentInfo[];
  /** Um agente chamado com @: quem atende já está decidido, e isto vale se o texto não disser o que vem depois. */
  mentionDefault?: RouteChoice;
  /** A mensagem foi enviada. */
  onSent: () => void;
  /** Cancelado (ou o envio depois de um cartão falhou): o texto e os anexos voltam ao campo. */
  onReturn: (content: string) => void;
  /** O envio direto (sem cartão) falhou: quem pediu decide (o campo devolve o texto; a fila de mensagens a segura). */
  onSendFailed: (content: string) => void;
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
      if (pending.mentionDefault) target = { ...target, directMention: true, routing: undefined };
      if (pending.turns?.length)
        target = {
          ...target,
          routing: { ...(target.routing ?? { choice: WHOLE_QUEUE_CHOICE, reason: '', manual: true }), turns: pending.turns },
        };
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
      else pending.onReturn(pending.content);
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
      // "Só ele" em uma execução anterior equivale a chamar o agente e voltar.
      const direct = pending.mentionDefault;
      const choice =
        direct?.kind === 'resume' && decision.choice.kind === 'onlyAgent' && !decision.choice.readOnly ? direct : decision.choice;
      const routing = { choice, reason: decision.reason };
      if (waitsForStart(choice, useSettingsStore.getState().permissionMode)) {
        if (!direct)
          setPreview(
            (current) => current && { ...current, message: { ...current.message, routing: { ...routing, turns: pending.turns } } },
          );
        setFlow({ phase: 'confirm', choice, reason: decision.reason });
        return true;
      }
      const isSent = await dispatch(pending, routeTargetOf(choice, routing));
      if (isSent) pending.onSent();
      else if (pending.turns?.length) pending.onReturn(pending.content);
      else pending.onSendFailed(pending.content);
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
    pending?.onReturn(pending.content);
  }, [finish]);

  // Outra conversa: a escolha desta não vale lá.
  useEffect(() => cancel, [conversationId, queueId, cancel]);

  function record(question: string, options: string[], answer: string, clarification = false) {
    const pending = pendingRef.current;
    if (!pending) return;
    const turns = [...(pending.turns ?? []), { question, options, answer, clarification }];
    const content = clarification ? pending.content.trim() + '\n\n' + question + '\n' + answer : pending.content;
    pendingRef.current = { ...pending, content, turns };
    setPreview(
      (prev) =>
        prev && {
          ...prev,
          message: { ...prev.message, content, routing: { choice: WHOLE_QUEUE_CHOICE, reason: '', manual: true, turns } },
        },
    );
  }
  const choose = (option: RouteOption) => {
    if (flow?.phase !== 'clarify' || !pendingRef.current) return;
    record(
      flow.question,
      flow.options.map((o) => o.label),
      option.label,
      true,
    );
    if (waitsForStart(option.choice, useSettingsStore.getState().permissionMode)) {
      setFlow({ phase: 'confirm', choice: option.choice, reason: option.label });
    } else void sendWith(option.choice, option.label);
  };
  const reply = (text: string) => {
    if (!pendingRef.current || !text.trim() || flow?.phase !== 'clarify') return;
    const answer = text.trim();
    const option = flow.options.find((o) => o.label === answer);
    if (option) return choose(option);
    record(
      flow.question,
      flow.options.map((o) => o.label),
      answer,
      true,
    );
    void ask();
  };
  return {
    flow,
    reply,
    preview: preview?.conversationId === conversationId && preview.queueId === queueId ? preview : null,
    start,
    cancel,
    retry: () => {
      if (flow?.phase !== 'failed') return;
      const t = messages().runs;
      record(t.autoRouting.failedTitle, [t.autoRouting.retry, t.routeTarget.wholeQueue], t.autoRouting.retry);
      void ask();
    },
    /** Depois do erro, sem perguntar de novo: a fila inteira, do início. */
    sendToWholeQueue: () => {
      if (flow?.phase !== 'failed') return;
      const t = messages().runs;
      record(t.autoRouting.failedTitle, [t.autoRouting.retry, t.routeTarget.wholeQueue], t.routeTarget.wholeQueue);
      if (waitsForStart(WHOLE_QUEUE_CHOICE, useSettingsStore.getState().permissionMode)) {
        setFlow({ phase: 'confirm', choice: WHOLE_QUEUE_CHOICE, reason: '' });
      } else void sendWith(WHOLE_QUEUE_CHOICE);
    },
    choose,
    confirm: () => {
      if (flow?.phase !== 'confirm') return;
      const t = messages().runs.autoRouting;
      record(t.confirmDescription, [t.start, t.cancel], t.start);
      void sendWith(flow.choice, flow.reason || undefined);
    },
  };
}
