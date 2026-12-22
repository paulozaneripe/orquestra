import { Badge, Tooltip } from '@mantine/core';
import { IconListNumbers, IconMessageCircle } from '@tabler/icons-react';

import { describeSequence, useCurrentQueue } from '../../hooks/useCurrentQueue';
import { useMessages } from '../../i18n';

/** Indica no compositor se o chat é livre ou de uma fila, com a sequência de agentes no tooltip. */
export function ChatContextChip() {
  const m = useMessages();
  const { queue, queueAgents } = useCurrentQueue();
  const label = queue ? m.chat.contextChip.queue(queue.name) : m.chat.freeChat;
  const tooltip = queue ? describeSequence(queueAgents) : m.chat.contextChip.freeChatHint;
  return (
    <Tooltip label={tooltip} openDelay={300} withArrow>
      <Badge
        variant="light"
        color={queue ? 'blue' : 'gray'}
        radius="xl"
        size="lg"
        tt="none"
        fw={500}
        leftSection={queue ? <IconListNumbers size={14} /> : <IconMessageCircle size={14} />}
        data-testid="chat-context"
      >
        {label}
      </Badge>
    </Tooltip>
  );
}
