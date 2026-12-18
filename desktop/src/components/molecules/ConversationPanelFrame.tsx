import { Box, Button, Group, Stack, Text, Title } from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';

import { useMessages } from '../../i18n';
import classes from './ConversationPanelFrame.module.css';
import { ScrollToEndPill } from './ScrollToEndPill';

/** Distância do fim a partir da qual a pílula de ir ao fim aparece. */
const AT_END_THRESHOLD_PX = 120;
/** Distância da pílula de ir ao fim até o fim da aba. */
const TO_END_BOTTOM_PX = 16;
/**
 * Rolagem que sobra além do cabeçalho fixo para ele se compactar. Com pouca sobra, o cabeçalho menor encurtaria a página a
 * ponto de desgrudar e crescer de novo, num vaivém.
 */
const MIN_SCROLL_TO_STICK_PX = 160;
/** Margem de baixo do cabeçalho fixo (a mesma do CSS), somada à compensação de quando ele encolhe grudado. */
const STICKY_MARGIN_BOTTOM_PX = 6;

/** O que o cabeçalho fixo recebe da moldura: se já está grudado no topo (com a página rolada) e como voltar ao topo. */
export interface StickyHeaderState {
  isStuck: boolean;
  scrollToTop: () => void;
}

interface ConversationPanelFrameProps {
  title: ReactNode;
  subtitle: ReactNode;
  isLoading: boolean;
  onRefresh: () => void;
  /** Coluna mais larga (diff). */
  isWide?: boolean;
  /** Pílula flutuante que desce até o fim, enquanto o fim não estiver à vista (como a do chat). */
  scrollToEndLabel?: string;
  /** Cabeçalho do conteúdo que fica grudado no topo ao rolar, com linha e sombra embaixo (ex.: o título da tarefa). */
  stickyHeader?: (state: StickyHeaderState) => ReactNode;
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
  stickyHeader,
  testId,
  children,
}: ConversationPanelFrameProps) {
  const m = useMessages();
  const scrollerRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const stickyRef = useRef<HTMLDivElement>(null);
  const expandedHeightRef = useRef(0);
  const [isAtEnd, setIsAtEnd] = useState(true);
  const [isStuck, setIsStuck] = useState(false);
  const hasScrollToEnd = scrollToEndLabel !== undefined;
  const tracksScroll = hasScrollToEnd || stickyHeader !== undefined;

  const updateScrollState = () => {
    const el = scrollerRef.current;
    if (!el) return;
    const scrollRoom = el.scrollHeight - el.clientHeight;
    setIsAtEnd(scrollRoom - el.scrollTop < AT_END_THRESHOLD_PX);
    const sticky = stickyRef.current;
    if (!sticky) return;
    // Grudado é quando o cabeçalho para na borda de cima da aba, com a página rolada.
    const offset = sticky.getBoundingClientRect().top - el.getBoundingClientRect().top;
    const stuckNow = el.scrollTop > 0 && scrollRoom > MIN_SCROLL_TO_STICK_PX && offset <= 1;
    // Solto, ele está na altura cheia: é dela que sai a compensação quando grudar (a tarefa pode ter carregado depois).
    if (!stuckNow && !sticky.dataset.stuck) expandedHeightRef.current = sticky.offsetHeight;
    setIsStuck(stuckNow);
  };

  // O conteúdo muda de altura sem rolar (a tarefa carrega, imagens entram): a seta e o cabeçalho acompanham.
  useEffect(() => {
    const content = contentRef.current;
    if (!tracksScroll || !content) return;
    const observer = new ResizeObserver(updateScrollState);
    observer.observe(content);
    return () => observer.disconnect();
  }, [tracksScroll]);

  const scrollToEnd = () => {
    const el = scrollerRef.current;
    el?.scrollTo({ top: el.scrollHeight, behavior: 'smooth' });
  };

  const scrollToTop = () => scrollerRef.current?.scrollTo({ top: 0, behavior: 'smooth' });

  // Grudado, o cabeçalho encolhe (ex.: o título numa linha). Sem compensar, o conteúdo abaixo subiria e o navegador
  // corrigiria a rolagem para mantê-lo no lugar, desfazendo a primeira rolada; a margem de baixo cobre o que ele encolheu e
  // a altura da página não muda.
  useLayoutEffect(() => {
    const sticky = stickyRef.current;
    if (!sticky) return;
    if (!isStuck) {
      sticky.style.marginBottom = '';
      expandedHeightRef.current = sticky.offsetHeight;
      return;
    }
    const shrunk = Math.max(0, expandedHeightRef.current - sticky.offsetHeight);
    sticky.style.marginBottom = `${STICKY_MARGIN_BOTTOM_PX + shrunk}px`;
  }, [isStuck]);

  return (
    <Box className={classes.panel} data-testid={testId}>
      <div
        ref={scrollerRef}
        className={classes.scroller}
        onScroll={tracksScroll ? updateScrollState : undefined}
        data-has-sticky={stickyHeader ? true : undefined}
        data-panel-scroller
      >
        <div ref={contentRef}>
          <Group justify="space-between" wrap="nowrap" className={classes.column} data-wide={isWide || undefined}>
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
          {stickyHeader && (
            <div ref={stickyRef} className={classes.sticky} data-stuck={isStuck || undefined} data-testid={`${testId}-sticky`}>
              <div className={classes.column} data-wide={isWide || undefined}>
                {stickyHeader({ isStuck, scrollToTop })}
              </div>
            </div>
          )}
          <Stack gap="md" className={classes.column} data-wide={isWide || undefined} mt={stickyHeader ? 0 : 'md'}>
            {children}
          </Stack>
        </div>
      </div>
      {hasScrollToEnd && !isAtEnd && (
        <ScrollToEndPill label={scrollToEndLabel} bottom={TO_END_BOTTOM_PX} onClick={scrollToEnd} testId={`${testId}-to-end`} />
      )}
    </Box>
  );
}
