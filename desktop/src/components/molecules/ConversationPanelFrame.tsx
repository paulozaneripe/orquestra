import { Box, Button, Group, Stack, Text, Title } from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';

import { useMessages } from '../../i18n';
import classes from './ConversationPanelFrame.module.css';
import { ScrollToEndPill } from './ScrollToEndPill';

/** Distância do fim a partir da qual a pílula de ir ao fim aparece. */
const AT_END_THRESHOLD_PX = 120;
/** Distância da pílula de ir ao fim até o fim da aba. */
const TO_END_BOTTOM_PX = 16;

interface ConversationPanelFrameProps {
  title: ReactNode;
  subtitle: ReactNode;
  isLoading: boolean;
  onRefresh: () => void;
  /** Coluna mais larga (diff). */
  isWide?: boolean;
  /** Pílula flutuante que desce até o fim, enquanto o fim não estiver à vista (como a do chat). */
  scrollToEndLabel?: string;
  testId: string;
  children: ReactNode;
}

/** Moldura das abas da conversa (MRs, Alterações, Tarefa): cobre o chat, com título, linha de situação e "Atualizar". */
export function ConversationPanelFrame({
  title,
  subtitle,
  isLoading,
  onRefresh,
  isWide,
  scrollToEndLabel,
  testId,
  children,
}: ConversationPanelFrameProps) {
  const m = useMessages();
  const scrollerRef = useRef<HTMLDivElement>(null);
  const columnRef = useRef<HTMLDivElement>(null);
  const [isAtEnd, setIsAtEnd] = useState(true);
  const hasScrollToEnd = scrollToEndLabel !== undefined;

  const updateIsAtEnd = () => {
    const el = scrollerRef.current;
    if (el) setIsAtEnd(el.scrollHeight - el.scrollTop - el.clientHeight < AT_END_THRESHOLD_PX);
  };

  // O conteúdo muda de altura sem rolar (a tarefa carrega, imagens entram): a seta acompanha.
  useEffect(() => {
    const column = columnRef.current;
    if (!hasScrollToEnd || !column) return;
    const observer = new ResizeObserver(updateIsAtEnd);
    observer.observe(column);
    return () => observer.disconnect();
  }, [hasScrollToEnd]);

  const scrollToEnd = () => {
    const el = scrollerRef.current;
    el?.scrollTo({ top: el.scrollHeight, behavior: 'smooth' });
  };

  return (
    <Box className={classes.panel} data-testid={testId}>
      <div ref={scrollerRef} className={classes.scroller} onScroll={hasScrollToEnd ? updateIsAtEnd : undefined} data-panel-scroller>
        <Stack ref={columnRef} gap="md" className={classes.column} data-wide={isWide || undefined}>
          <Group justify="space-between" wrap="nowrap">
            <div>
              <Title order={4} fw={600}>
                {title}
              </Title>
              <Text size="xs" c="dimmed">
                {subtitle}
              </Text>
            </div>
            <Button
              size="compact-sm"
              variant="default"
              leftSection={<IconRefresh size={14} />}
              loading={isLoading}
              onClick={onRefresh}
              data-testid={`${testId}-refresh`}
            >
              {m.common.actions.refresh}
            </Button>
          </Group>
          {children}
        </Stack>
      </div>
      {hasScrollToEnd && !isAtEnd && (
        <ScrollToEndPill label={scrollToEndLabel} bottom={TO_END_BOTTOM_PX} onClick={scrollToEnd} testId={`${testId}-to-end`} />
      )}
    </Box>
  );
}
