import { ActionIcon, Badge, Box, Group, Stack, Text, Tooltip } from '@mantine/core';
import { IconArrowUp, IconClockHour4, IconPaperclip, IconPencil, IconTrash } from '@tabler/icons-react';

import type { QueuedMessagesHold } from '../../config/queuedMessages';
import { useMessages } from '../../i18n';
import type { QueuedMessage } from '../../stores/useQueuedMessagesStore';
import classes from './QueuedMessageList.module.css';

interface QueuedMessageListProps {
  messages: QueuedMessage[];
  hold: QueuedMessagesHold | null;
  onSendNow: (id: string) => void;
  onEdit: (id: string) => void;
  onRemove: (id: string) => void;
}

/** Mensagens escritas enquanto a IA trabalhava, com o motivo de ainda não terem saído e as ações de cada uma. */
export function QueuedMessageList({ messages, hold, onSendNow, onEdit, onRemove }: QueuedMessageListProps) {
  const m = useMessages().chat.queued;
  if (messages.length === 0) return null;
  const reason = hold === 'decision' || hold === 'interrupted' || hold === 'failed' ? m[hold] : m.waiting;
  const sendNowLabel = hold === 'busy' ? m.sendNowWhileBusy : m.sendNow;

  return (
    <Stack gap={2} className={classes.list} data-testid="queued-messages" data-hold={hold ?? undefined}>
      <Group gap={6} wrap="nowrap" className={classes.header}>
        <IconClockHour4 size={14} />
        <Text size="xs" fw={600}>
          {m.title(messages.length)}
        </Text>
        <Text size="xs" truncate>
          {reason}
        </Text>
      </Group>
      {messages.map((message) => (
        <Group key={message.id} gap={6} wrap="nowrap" className={classes.item} data-testid="queued-message">
          <Text size="sm" className={classes.text} title={message.text}>
            {message.text}
          </Text>
          {message.attachments.length > 0 && (
            <Tooltip label={m.attachments(message.attachments.length)} withArrow>
              <Group gap={2} wrap="nowrap" c="dimmed">
                <IconPaperclip size={14} />
                <Text size="xs">{message.attachments.length}</Text>
              </Group>
            </Tooltip>
          )}
          {message.hasFailed && (
            <Badge size="xs" color="red" variant="light" tt="none">
              {m.sendFailed}
            </Badge>
          )}
          <Box style={{ flexShrink: 0 }}>
            <Group gap={2} wrap="nowrap">
              <Tooltip label={sendNowLabel} withArrow>
                <ActionIcon
                  variant="subtle"
                  color="gray"
                  size="sm"
                  aria-label={sendNowLabel}
                  loading={message.isSendNowRequested}
                  onClick={() => onSendNow(message.id)}
                  data-testid="queued-send-now"
                >
                  <IconArrowUp size={15} />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={m.edit} withArrow>
                <ActionIcon
                  variant="subtle"
                  color="gray"
                  size="sm"
                  aria-label={m.edit}
                  onClick={() => onEdit(message.id)}
                  data-testid="queued-edit"
                >
                  <IconPencil size={15} />
                </ActionIcon>
              </Tooltip>
              <Tooltip label={m.remove} withArrow>
                <ActionIcon
                  variant="subtle"
                  color="gray"
                  size="sm"
                  aria-label={m.remove}
                  onClick={() => onRemove(message.id)}
                  data-testid="queued-remove"
                >
                  <IconTrash size={15} />
                </ActionIcon>
              </Tooltip>
            </Group>
          </Box>
        </Group>
      ))}
    </Stack>
  );
}
