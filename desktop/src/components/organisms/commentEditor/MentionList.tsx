import { Paper, Portal, Text, UnstyledButton } from '@mantine/core';

import type { IssueUser } from '../../../core/types';
import { useMessages } from '../../../i18n';
import { avatarColorOf } from '../../../utils/userProfile';
import { UserAvatar } from '../../atoms/UserAvatar';
import classes from './CommentEditor.module.css';

/** Sugestões abertas de uma menção: os usuários achados, o destacado, onde abrir e o que fazer ao escolher. */
export interface MentionSuggestions {
  users: IssueUser[];
  index: number;
  /** Ponto da tela logo abaixo de onde o @ foi digitado (ou do campo, no Markdown). */
  anchor: { left: number; top: number };
  select: (user: IssueUser) => void;
}

/** A lista do @: usuários do YouTrack com avatar, nome e login; setas escolhem e Enter (ou o clique) menciona. */
export function MentionList({ suggestions }: { suggestions: MentionSuggestions }) {
  const m = useMessages().panels.task.editor;
  const { users, index, anchor, select } = suggestions;
  return (
    <Portal>
      <Paper className={classes.mentionList} style={{ left: anchor.left, top: anchor.top }} shadow="md" data-testid="mention-list">
        {users.length === 0 && (
          <Text size="xs" c="dimmed" px={10} py={6}>
            {m.noUsers}
          </Text>
        )}
        {users.map((user, position) => (
          <UnstyledButton
            key={user.login}
            className={classes.mentionItem}
            data-active={position === index || undefined}
            // Antes do blur do editor: o clique escolhe sem tirar o foco do texto.
            onMouseDown={(event) => {
              event.preventDefault();
              select(user);
            }}
            data-testid="mention-option"
          >
            <UserAvatar name={user.name} color={avatarColorOf(user.login)} size={22} />
            <span className={classes.mentionName}>{user.name}</span>
            <span className={classes.mentionLogin}>{user.login}</span>
          </UnstyledButton>
        ))}
      </Paper>
    </Portal>
  );
}

/** Teclas da lista aberta: setas movem o destaque, Enter ou Tab mencionam, Esc fecha. Devolve se a tecla foi usada. */
export function handleMentionKey(
  key: string,
  suggestions: MentionSuggestions,
  setIndex: (index: number) => void,
  close: () => void,
): boolean {
  const count = suggestions.users.length;
  if (key === 'ArrowDown' && count > 0) {
    setIndex((suggestions.index + 1) % count);
    return true;
  }
  if (key === 'ArrowUp' && count > 0) {
    setIndex((suggestions.index - 1 + count) % count);
    return true;
  }
  if ((key === 'Enter' || key === 'Tab') && count > 0) {
    suggestions.select(suggestions.users[suggestions.index]);
    return true;
  }
  if (key === 'Escape') {
    close();
    return true;
  }
  return false;
}
