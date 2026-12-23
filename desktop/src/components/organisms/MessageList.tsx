import { Box, Loader, Text } from '@mantine/core';
import {
  Fragment,
  useMemo,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type CSSProperties,
  type WheelEvent,
} from 'react';

import type { Message } from '../../core/types';
import { useMessages } from '../../i18n';
import { DecisionRecord } from '../molecules/Decision';
import { useDecisionHistory, historyOf } from '../../stores/useDecisionHistory';
import { useChatStore } from '../../stores/useChatStore';
import { ScrollToEndPill } from '../molecules/ScrollToEndPill';
import { MessageItem } from './MessageItem';
import classes from './MessageList.module.css';

const STICK_TO_BOTTOM_THRESHOLD_PX = 120;
/** Distância do topo em que as mensagens anteriores começam a carregar, antes de o usuário chegar ao fim. */
const LOAD_OLDER_THRESHOLD_PX = 400;
/** Espaço entre a última mensagem e o que flutua sobre o fim da lista. */
const LAST_MESSAGE_GAP_PX = 24;
/** Espaço entre a pílula de ir ao fim e o campo de mensagem. */
const FOLLOW_PILL_GAP_PX = 12;

interface MessageListProps {
  messages: Message[];
  decisions?: ReactNode;
  hasOlderMessages: boolean;
  isLoadingOlder: boolean;
  onLoadOlder: () => void;
  /** Altura do que flutua sobre o fim da lista (o campo de mensagem): a última mensagem fica acima dele. */
  bottomInset?: number;
  /** Distância do fim do campo de mensagem ao fim da janela: a barra de rolagem termina ali. */
  scrollbarBottomInset?: number;
  /** A IA está trabalhando (chat livre respondendo ou fila em andamento): no lugar da pílula, os pontos animados. */
  isResponding?: boolean;
}

/**
 * Lista de mensagens que acompanha o streaming enquanto o usuário estiver no fim da conversa. Rolar para cima deixa de
 * acompanhar; a pílula acima do campo de mensagem volta ao fim e acompanha de novo.
 * Conversas longas abrem só com as mensagens recentes; as anteriores entram ao rolar para cima, sem pular a leitura.
 */
export function MessageList({
  messages,
  decisions,
  hasOlderMessages,
  isLoadingOlder,
  onLoadOlder,
  bottomInset = 0,
  scrollbarBottomInset = 0,
  isResponding = false,
}: MessageListProps) {
  const m = useMessages();
  const id = useChatStore((s) => s.activeConversationId);
  const saved = useDecisionHistory((s) => (id ? s[id] : undefined));
  const history = useMemo(() => saved ?? (id ? historyOf(id) : {}), [id, saved]);
  const viewportRef = useRef<HTMLDivElement>(null);
  const columnRef = useRef<HTMLDivElement>(null);
  const isPinnedToBottom = useRef(true);
  // Espelho de `isPinnedToBottom` para a seta: muda só quando acompanhar começa ou para.
  const [isFollowing, setIsFollowing] = useState(true);
  const setPinned = (isPinned: boolean) => {
    isPinnedToBottom.current = isPinned;
    setIsFollowing(isPinned);
  };
  /** Posição antes de pedir a página anterior: depois que ela entra, a mesma mensagem continua no mesmo lugar. */
  const anchor = useRef<{ firstId: string; scrollTop: number; scrollHeight: number } | null>(null);

  const requestOlder = () => {
    const el = viewportRef.current;
    if (!el || !hasOlderMessages || isLoadingOlder || messages.length === 0) return;
    anchor.current = { firstId: messages[0].id, scrollTop: el.scrollTop, scrollHeight: el.scrollHeight };
    onLoadOlder();
  };

  const handleScroll = () => {
    const el = viewportRef.current;
    if (!el) return;
    setPinned(el.scrollHeight - el.scrollTop - el.clientHeight < STICK_TO_BOTTOM_THRESHOLD_PX);
    if (el.scrollTop < LOAD_OLDER_THRESHOLD_PX) requestOlder();
  };

  // A roda para cima para de acompanhar na hora, mesmo perto do fim (onde a rolagem sozinha ainda contaria como "no fim").
  const handleWheel = (event: WheelEvent<HTMLDivElement>) => {
    if (event.deltaY < 0) setPinned(false);
  };

  const followToBottom = () => {
    const el = viewportRef.current;
    if (!el) return;
    setPinned(true);
    el.scrollTop = el.scrollHeight;
  };

  // Antes da pintura: mensagens anteriores entraram em cima, então a rolagem desce o mesmo tanto que a lista cresceu.
  useLayoutEffect(() => {
    const el = viewportRef.current;
    const saved = anchor.current;
    if (!el || !saved || messages[0]?.id === saved.firstId) return;
    el.scrollTop = saved.scrollTop + (el.scrollHeight - saved.scrollHeight);
    anchor.current = null;
  }, [messages]);

  // Também quando o campo flutuante cresce (ex.: a faixa de ações aparece): quem estava no fim continua vendo o fim.
  useEffect(() => {
    const el = viewportRef.current;
    if (el && isPinnedToBottom.current) el.scrollTop = el.scrollHeight;
  }, [messages, bottomInset]);

  // A conversa também cresce sem mensagem nova: as ferramentas que o agente chama (que vêm de outra loja), blocos de código
  // e imagens que terminam de carregar. Quem acompanha o fim continua vendo o fim, acima do campo de mensagem. A janela
  // mudando de tamanho também conta.
  useEffect(() => {
    const el = viewportRef.current;
    const column = columnRef.current;
    if (!el || !column) return;
    const observer = new ResizeObserver(() => {
      if (isPinnedToBottom.current) el.scrollTop = el.scrollHeight;
    });
    observer.observe(column);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  // Página que não enche a tela não tem como rolar: busca a anterior direto.
  useEffect(() => {
    const el = viewportRef.current;
    if (el && el.scrollHeight <= el.clientHeight) requestOlder();
  });

  return (
    <div className={classes.frame}>
      <div
        ref={viewportRef}
        className={classes.viewport}
        style={{ paddingBottom: bottomInset + LAST_MESSAGE_GAP_PX, '--o-scrollbar-bottom': `${scrollbarBottomInset}px` } as CSSProperties}
        onScroll={handleScroll}
        onWheel={handleWheel}
        data-testid="message-list"
      >
        <Box ref={columnRef} className={classes.column}>
          {hasOlderMessages && (
            <Box className={classes.older} data-testid="older-messages">
              {isLoadingOlder ? (
                <Loader type="dots" size="sm" color="var(--o-text-dimmed)" />
              ) : (
                <Text size="xs" c="dimmed">
                  {m.chat.message.olderHint}
                </Text>
              )}
            </Box>
          )}
          {messages.map((message, index) => (
            <Fragment key={message.id}>
              <MessageItem
                message={message}
                savedAnswer={messages[index + 1]?.role === 'user' ? messages[index + 1].content : undefined}
                isLatest={index === messages.length - 1 && !history[message.id]}
              />
              {history[message.id]?.map((turn, i) => (
                <DecisionRecord turn={turn} key={i} />
              ))}
            </Fragment>
          ))}
          {decisions}
        </Box>
      </div>
      {!isFollowing && (
        <ScrollToEndPill
          label={isResponding ? m.chat.message.followWorking : m.chat.message.followEnd}
          title={isResponding ? m.chat.message.followWorking : m.chat.message.followTitle}
          isWorking={isResponding}
          bottom={bottomInset + FOLLOW_PILL_GAP_PX}
          onClick={followToBottom}
          testId="follow-latest"
        />
      )}
    </div>
  );
}
