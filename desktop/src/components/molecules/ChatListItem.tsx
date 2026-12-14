import { ActionIcon, Menu, Text, TextInput, UnstyledButton } from '@mantine/core';
import { IconDots, IconPencil, IconTrash } from '@tabler/icons-react';
import { useRef, useState, type KeyboardEvent } from 'react';

import { useMessages } from '../../i18n';
import classes from './ChatListItem.module.css';

interface ChatListItemProps {
  title: string;
  isActive: boolean;
  isStreaming: boolean;
  onSelect: () => void;
  /** Rejeita com a mensagem do núcleo quando o título não é aceito. */
  onRename: (title: string) => Promise<void>;
  onDelete: () => void;
}

export function ChatListItem({ title, isActive, isStreaming, onSelect, onRename, onDelete }: ChatListItemProps) {
  const m = useMessages();
  const [draft, setDraft] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Enter/Esc já decidiram a edição: a saída do campo que vem em seguida não envia de novo.
  const isSettled = useRef(false);

  const startEditing = () => {
    isSettled.current = false;
    setDraft(title);
  };

  const stopEditing = () => {
    setDraft(null);
    setError(null);
  };

  // Enter ou sair do campo salva; título igual ou vazio só cancela.
  const commit = async () => {
    if (draft === null || isSettled.current) return;
    const next = draft.trim();
    if (!next || next === title) return stopEditing();
    isSettled.current = true;
    try {
      await onRename(next);
      stopEditing();
    } catch (cause) {
      isSettled.current = false;
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const handleKey = (event: KeyboardEvent) => {
    if (event.key === 'Enter') void commit();
    if (event.key === 'Escape') {
      isSettled.current = true;
      stopEditing();
    }
  };

  if (draft !== null)
    return (
      <TextInput
        className={classes.rename}
        size="xs"
        radius="md"
        value={draft}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onKeyDown={handleKey}
        onBlur={() => void commit()}
        onFocus={(event) => event.currentTarget.select()}
        error={error}
        autoFocus
        aria-label={m.chat.conversationItem.renameLabel}
        data-testid="conversation-rename-input"
      />
    );

  return (
    <div className={classes.item} data-active={isActive || undefined} data-testid="conversation-item">
      <UnstyledButton className={classes.title} onClick={onSelect} onDoubleClick={startEditing}>
        <Text size="sm" truncate="end">
          {title}
        </Text>
      </UnstyledButton>
      {isStreaming && <span className={classes.pulse} aria-label={m.chat.conversationItem.responding} />}
      <Menu position="bottom-start" withinPortal shadow="md">
        <Menu.Target>
          <ActionIcon className={classes.menu} variant="subtle" color="gray" size="sm" aria-label={m.chat.conversationItem.options}>
            <IconDots size={16} />
          </ActionIcon>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item leftSection={<IconPencil size={14} />} onClick={startEditing} data-testid="conversation-rename">
            {m.common.actions.rename}
          </Menu.Item>
          <Menu.Item color="red" leftSection={<IconTrash size={14} />} onClick={onDelete}>
            {m.common.actions.delete}
          </Menu.Item>
        </Menu.Dropdown>
      </Menu>
    </div>
  );
}
