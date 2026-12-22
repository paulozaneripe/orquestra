import { ActionIcon, CloseButton, Group, Text, TextInput, Tooltip } from '@mantine/core';
import { IconLock, IconPencil } from '@tabler/icons-react';
import { useState, type KeyboardEvent } from 'react';

import { useMessages } from '../../i18n';
import classes from './QueueNameHeader.module.css';

const MAX_NAME_LENGTH = 40;

interface QueueNameHeaderProps {
  name: string;
  onChange: (name: string) => void;
  /** Nome gravado: um nome apagado volta para ele. Ausente numa fila nova, que já abre com o campo. */
  savedName?: string;
  /** Fila padrão: o nome não muda e, no lugar do lápis, um cadeado explica a trava. */
  isLocked: boolean;
  onClose: () => void;
}

/** Cabeçalho do editor da fila: o nome dela, editado ali mesmo pelo lápis. */
export function QueueNameHeader({ name, onChange, savedName, isLocked, onClose }: QueueNameHeaderProps) {
  const m = useMessages();
  const t = m.runs.queueEditor;
  const isNew = savedName === undefined;
  const [isEditing, setIsEditing] = useState(isNew);

  const finishEditing = () => {
    if (isNew) return;
    if (!name.trim()) onChange(savedName);
    setIsEditing(false);
  };

  // Enter não envia o formulário e, renomeando, Esc desfaz sem fechar o editor (`data-mantine-stop-propagation`).
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter') event.preventDefault();
    if (isNew || (event.key !== 'Enter' && event.key !== 'Escape')) return;
    if (event.key === 'Escape') onChange(savedName);
    setIsEditing(false);
  };

  return (
    <Group justify="space-between" wrap="nowrap" gap="sm" className={classes.header}>
      {isEditing ? (
        <TextInput
          aria-label={t.nameAria}
          placeholder={isNew ? t.newNamePlaceholder : t.namePlaceholder}
          value={name}
          onChange={(e) => onChange(e.currentTarget.value)}
          onBlur={finishEditing}
          onKeyDown={handleKeyDown}
          maxLength={MAX_NAME_LENGTH}
          required
          autoFocus
          data-autofocus
          className={classes.input}
          data-mantine-stop-propagation={!isNew || undefined}
          data-testid="queue-name-input"
        />
      ) : (
        <Group gap={6} wrap="nowrap" className={classes.title}>
          <Text className={classes.name} truncate="end" data-testid="queue-name">
            {isLocked ? t.lockedName(name) : name}
          </Text>
          {isLocked ? (
            <Tooltip label={t.lockedNotice} multiline w={260} openDelay={200}>
              <IconLock size={15} className={classes.lock} role="img" aria-label={t.lockedNotice} data-testid="queue-locked" />
            </Tooltip>
          ) : (
            <Tooltip label={t.rename} openDelay={300}>
              <ActionIcon variant="subtle" color="gray" size="sm" onClick={() => setIsEditing(true)} aria-label={t.rename}>
                <IconPencil size={15} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      )}
      <CloseButton onClick={onClose} aria-label={m.common.actions.close} data-testid="queue-editor-close" />
    </Group>
  );
}
