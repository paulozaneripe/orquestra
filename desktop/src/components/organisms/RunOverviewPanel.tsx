import { Center, Group, Loader, Pagination, ScrollArea, Select, Stack, Tabs, Text } from '@mantine/core';
import { useEffect, useState } from 'react';

import { RUN_ACTIVITY_FILTERS, RUN_OVERVIEW_PAGE_SIZES, runActivityFilterText, type RunOverviewPageSize } from '../../config/orchestration';
import type { RunActivity } from '../../core/types';
import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { selectRunOverviewPageSize, useRunOverviewStore } from '../../stores/useRunOverviewStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { PILL_TAB_COUNT_CLASS, PILL_TABS_PROPS } from '../molecules/pillTabs';
import { RunOverviewRow } from '../molecules/RunOverviewRow';
import classes from './RunOverviewPanel.module.css';

/** Valor da aba "Todas" (o filtro nulo). */
const ALL = 'all';
/** De quanto em quanto tempo a duração das execuções andando avança na tela. */
const CLOCK_TICK_MS = 30_000;

/** Painel Acompanhar execuções: cada conversa de fila com a execução mais recente, filtrada pela situação. */
export function RunOverviewPanel() {
  const t = useMessages().runs.overview;
  const { activity, page, items, counts, total: filteredTotal, isLoading, error } = useRunOverviewStore();
  const { setActivity, setVisible, setPage } = useRunOverviewStore.getState();
  const pageSize = useSettingsStore((s) => s.runOverviewPageSize);
  const agents = useCoreStore((s) => s.agents);
  const queues = useCoreStore((s) => s.queues);
  const openConversation = useChatStore((s) => s.openConversation);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    setVisible(true);
    return () => setVisible(false);
  }, [setVisible]);

  useEffect(() => {
    if (counts.running === 0) return;
    const timer = setInterval(() => setNow(Date.now()), CLOCK_TICK_MS);
    return () => clearInterval(timer);
  }, [counts.running]);

  const total = counts.running + counts.waitingForUser + counts.done + counts.stopped;
  const countOf = (filter: RunActivity | null) => (filter ? counts[filter] : total);
  const description = runActivityFilterText(activity).description;
  const pageCount = Math.max(1, Math.ceil(filteredTotal / pageSize));
  const firstShown = (page - 1) * pageSize + 1;

  return (
    <section className={classes.panel} data-testid="run-overview">
      <div className={classes.column} style={{ paddingTop: 20 }}>
        <Tabs
          value={activity ?? ALL}
          onChange={(value) => setActivity(!value || value === ALL ? null : (value as RunActivity))}
          {...PILL_TABS_PROPS}
        >
          <Tabs.List>
            {RUN_ACTIVITY_FILTERS.map((filter) => (
              <Tabs.Tab
                key={filter ?? ALL}
                value={filter ?? ALL}
                rightSection={<span className={PILL_TAB_COUNT_CLASS}>{countOf(filter)}</span>}
                data-testid={`run-overview-filter-${filter ?? ALL}`}
              >
                {runActivityFilterText(filter).label}
              </Tabs.Tab>
            ))}
          </Tabs.List>
        </Tabs>
        <Text size="xs" c="dimmed" ta="center" mt={-6} mb={12}>
          {description}
        </Text>
      </div>
      <ScrollArea className={classes.scroll} type="hover" scrollbarSize={8}>
        <div className={classes.column} style={{ paddingBottom: 24 }}>
          {error && (
            <Text size="sm" c="red" ta="center" py="md">
              {t.loadError(error)}
            </Text>
          )}
          {!error && items.length === 0 && (
            <Center py={48}>
              {isLoading ? (
                <Loader size="sm" />
              ) : (
                <Text size="sm" c="dimmed" ta="center" maw={420}>
                  {activity === null ? t.emptyAll : t.emptyFiltered}
                </Text>
              )}
            </Center>
          )}
          <Stack gap={8}>
            {items.map((overview) => (
              <RunOverviewRow
                key={overview.conversationId}
                overview={overview}
                queue={queues.find((queue) => queue.id === overview.queueId)}
                agents={agents}
                now={now}
                onOpen={() => void openConversation(overview.conversationId)}
              />
            ))}
          </Stack>
          {filteredTotal > 0 && (
            <Group justify="space-between" mt="md" gap="sm" data-testid="run-overview-pagination">
              <Text size="xs" c="dimmed">
                {t.range(firstShown, firstShown + items.length - 1, filteredTotal)}
              </Text>
              <Group gap="sm">
                {pageCount > 1 && <Pagination total={pageCount} value={page} onChange={setPage} size="sm" />}
                <Select
                  data={RUN_OVERVIEW_PAGE_SIZES.map((size) => ({ value: String(size), label: t.pageSize(size) }))}
                  value={String(pageSize)}
                  onChange={(value) => value && selectRunOverviewPageSize(Number(value) as RunOverviewPageSize)}
                  allowDeselect={false}
                  size="xs"
                  w={130}
                  aria-label={t.pageSizeAria}
                  data-testid="run-overview-page-size"
                />
              </Group>
            </Group>
          )}
        </div>
      </ScrollArea>
    </section>
  );
}
