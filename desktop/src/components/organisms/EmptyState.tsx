import { Group, Stack, Text, Title, Tooltip, UnstyledButton } from '@mantine/core';
import { IconCode, IconListDetails, IconMessage, IconSparkles } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import { planApprovalSentence } from '../../config/queueFlow';
import { describeSequence, useCurrentQueue } from '../../hooks/useCurrentQueue';
import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { useUiStore } from '../../stores/useUiStore';
import classes from './EmptyState.module.css';

interface EmptyStateProps {
  composer: ReactNode;
}

type StartKind = 'softwareDevelopment' | 'describeQueue' | 'buildQueue' | 'freeChat';

const START_ICON: Record<StartKind, typeof IconCode> = {
  softwareDevelopment: IconCode,
  describeQueue: IconSparkles,
  buildQueue: IconListDetails,
  freeChat: IconMessage,
};

/** "Por onde começamos?": a fila (ou o chat livre) desta conversa nova e, abaixo do campo, atalhos para começar de outro jeito. */
export function EmptyState({ composer }: EmptyStateProps) {
  const m = useMessages();
  const t = m.chat.emptyState;
  const { queue, queueAgents } = useCurrentQueue();
  const queues = useCoreStore((s) => s.queues);
  const defaultQueue = queues.find((candidate) => candidate.isBuiltIn);
  const { startQueueChat, startFreeChat, describeQueueInFreeChat } = useChatStore.getState();
  // Os atalhos levam a outro jeito de começar: o que já está escolhido (a fila Padrão ou o chat livre) fica de fora.
  const starts: { kind: StartKind; onClick: () => void }[] = [
    ...(defaultQueue && queue?.id !== defaultQueue.id
      ? [{ kind: 'softwareDevelopment' as const, onClick: () => startQueueChat(defaultQueue.id) }]
      : []),
    { kind: 'describeQueue', onClick: describeQueueInFreeChat },
    { kind: 'buildQueue', onClick: () => useUiStore.getState().openQueueEditor({ mode: 'create' }) },
    ...(queue ? [{ kind: 'freeChat' as const, onClick: startFreeChat }] : []),
  ];
  return (
    <Stack className={classes.wrapper} align="center" justify="center" gap={queue ? 40 : 24}>
      <Stack gap={6} align="center">
        <Title order={2} fw={500} c="var(--o-text)">
          {t.title}
        </Title>
        {queue ? (
          <>
            <Text size="sm" c="dimmed" ta="center" data-testid="empty-queue-sequence">
              {t.queueSequence(queue.name, describeSequence(queueAgents))}
            </Text>
            <Text size="xs" c="dimmed" ta="center" maw={560}>
              {t.queueFlow(planApprovalSentence(queue.planApproval))}
            </Text>
          </>
        ) : (
          <Text size="sm" c="dimmed" ta="center">
            {t.freeChat}
          </Text>
        )}
      </Stack>
      <Stack gap={10} className={classes.composer}>
        {composer}
        <Group gap={6} justify="center">
          {starts.map(({ kind, onClick }) => {
            const Icon = START_ICON[kind];
            return (
              <Tooltip key={kind} label={t.start[kind].description} openDelay={400}>
                <UnstyledButton className={classes.start} onClick={onClick} data-testid={`start-${kind}`}>
                  <Icon size={14} />
                  {t.start[kind].title}
                </UnstyledButton>
              </Tooltip>
            );
          })}
        </Group>
      </Stack>
    </Stack>
  );
}
