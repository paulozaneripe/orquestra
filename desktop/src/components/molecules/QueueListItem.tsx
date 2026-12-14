import { ActionIcon, Text, Tooltip, UnstyledButton } from '@mantine/core';
import { IconListNumbers, IconPencil } from '@tabler/icons-react';

import type { AgentProfile, OrchestrationQueue } from '../../core/types';
import { describeSequence } from '../../hooks/useCurrentQueue';
import { useMessages } from '../../i18n';
import classes from './QueueListItem.module.css';

interface QueueListItemProps {
  queue: OrchestrationQueue;
  /** Agentes da fila, na ordem. */
  agents: AgentProfile[];
  isActive: boolean;
  onSelect: () => void;
  /** Na fila padrão, o editor muda só como a fila anda. */
  onEdit: () => void;
}

/** Fila na barra lateral: nome, cores dos agentes na ordem e lápis. */
export function QueueListItem({ queue, agents, isActive, onSelect, onEdit }: QueueListItemProps) {
  const m = useMessages();
  return (
    <div className={classes.item} data-active={isActive || undefined}>
      <Tooltip label={describeSequence(agents)} openDelay={400} position="right" withArrow>
        <UnstyledButton className={classes.select} onClick={onSelect} data-testid={`queue-${queue.id}`}>
          <IconListNumbers size={18} className={classes.icon} />
          <Text size="sm" truncate="end" style={{ flex: 1 }}>
            {queue.name}
          </Text>
          <span className={classes.dots} aria-hidden>
            {agents.map((agent) => (
              <span key={agent.id} className={classes.dot} style={{ background: agent.appearance.color }} />
            ))}
          </span>
        </UnstyledButton>
      </Tooltip>
      <Tooltip label={m.chat.queueItem.edit} openDelay={300}>
        <ActionIcon
          className={classes.edit}
          variant="subtle"
          color="gray"
          size="sm"
          onClick={onEdit}
          aria-label={m.chat.queueItem.editNamed(queue.name)}
        >
          <IconPencil size={14} />
        </ActionIcon>
      </Tooltip>
    </div>
  );
}
