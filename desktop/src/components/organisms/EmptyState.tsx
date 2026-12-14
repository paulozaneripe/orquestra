import { Stack, Text, Title } from '@mantine/core';
import type { ReactNode } from 'react';

import { planApprovalSentence } from '../../config/queueFlow';
import { describeSequence, useCurrentQueue } from '../../hooks/useCurrentQueue';
import { useMessages } from '../../i18n';
import classes from './EmptyState.module.css';

interface EmptyStateProps {
  composer: ReactNode;
}

export function EmptyState({ composer }: EmptyStateProps) {
  const m = useMessages();
  const { queue, queueAgents } = useCurrentQueue();
  return (
    <Stack className={classes.wrapper} align="center" justify="center" gap={28}>
      <Stack gap={6} align="center">
        <Title order={2} fw={500} c="var(--o-text)">
          {m.chat.emptyState.title}
        </Title>
        {queue ? (
          <>
            <Text size="sm" c="dimmed" ta="center" data-testid="empty-queue-sequence">
              {m.chat.emptyState.queueSequence(queue.name, describeSequence(queueAgents))}
            </Text>
            <Text size="xs" c="dimmed" ta="center" maw={560}>
              {m.chat.emptyState.queueFlow(planApprovalSentence(queue.planApproval))}
            </Text>
          </>
        ) : (
          <Text size="sm" c="dimmed" ta="center">
            {m.chat.emptyState.freeChat}
          </Text>
        )}
      </Stack>
      <div className={classes.composer}>{composer}</div>
    </Stack>
  );
}
