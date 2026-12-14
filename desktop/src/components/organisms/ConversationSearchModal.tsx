import { Loader, Modal, Stack, TextInput, UnstyledButton } from '@mantine/core';
import { useDebouncedValue } from '@mantine/hooks';
import { IconSearch } from '@tabler/icons-react';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

import { coreClient } from '../../core/coreClient';
import type { ConversationSearchHit, SnippetPart } from '../../core/types';
import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useUiStore } from '../../stores/useUiStore';
import { formatShortDate } from '../../utils/dates';
import { notifyError } from '../../utils/notify';
import classes from './ConversationSearchModal.module.css';

/** Espera entre digitar e buscar: evita uma consulta por tecla. */
const SEARCH_DEBOUNCE_MS = 200;
/** Conversas mostradas antes de digitar. */
const RECENT_LIMIT = 8;

interface ResultItem {
  conversationId: string;
  title: string;
  updatedAt: string;
  snippet: SnippetPart[] | null;
}

function Snippet({ parts }: { parts: SnippetPart[] }) {
  return (
    <div className={classes.snippet}>
      {parts.map((part, index) => (part.matched ? <mark key={index}>{part.text}</mark> : <span key={index}>{part.text}</span>))}
    </div>
  );
}

/** Conteúdo montado só com a janela aberta: a busca recomeça vazia a cada abertura. */
function SearchPanel({ onClose }: { onClose: () => void }) {
  const m = useMessages();
  const conversations = useChatStore((s) => s.conversations);
  const openConversation = useChatStore((s) => s.openConversation);
  const [query, setQuery] = useState('');
  const [debouncedQuery] = useDebouncedValue(query.trim(), SEARCH_DEBOUNCE_MS);
  const [hits, setHits] = useState<ConversationSearchHit[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const latestQuery = useRef('');

  useEffect(() => {
    latestQuery.current = debouncedQuery;
    if (!debouncedQuery) return setHits([]);
    setIsSearching(true);
    coreClient
      .searchConversations(debouncedQuery)
      // Só a resposta da última consulta vale: uma lenta não sobrescreve a mais nova.
      .then((result) => latestQuery.current === debouncedQuery && setHits(result))
      .catch((error) => notifyError(m.chat.search.failed, error))
      .finally(() => latestQuery.current === debouncedQuery && setIsSearching(false));
  }, [debouncedQuery]);

  const isShowingRecent = query.trim() === '';
  const items: ResultItem[] = isShowingRecent
    ? conversations.slice(0, RECENT_LIMIT).map((c) => ({ conversationId: c.id, title: c.title, updatedAt: c.updatedAt, snippet: null }))
    : hits;

  useEffect(() => setActiveIndex(0), [isShowingRecent, hits]);

  const open = (item: ResultItem | undefined) => {
    if (!item) return;
    onClose();
    void openConversation(item.conversationId);
  };

  const handleKey = (event: KeyboardEvent) => {
    if (event.key === 'ArrowDown') setActiveIndex((i) => Math.min(i + 1, items.length - 1));
    if (event.key === 'ArrowUp') setActiveIndex((i) => Math.max(i - 1, 0));
    if (event.key === 'Enter') open(items[activeIndex]);
    if (['ArrowDown', 'ArrowUp', 'Enter'].includes(event.key)) event.preventDefault();
  };

  const isWaiting = !isShowingRecent && (isSearching || debouncedQuery !== query.trim());
  return (
    <Stack gap={6}>
      <TextInput
        className={classes.input}
        size="md"
        radius="md"
        placeholder={m.chat.search.placeholder}
        leftSection={<IconSearch size={18} />}
        rightSection={isWaiting ? <Loader size="xs" /> : null}
        value={query}
        onChange={(event) => setQuery(event.currentTarget.value)}
        onKeyDown={handleKey}
        data-autofocus
        data-testid="conversation-search-input"
      />
      <div className={classes.results} data-testid="conversation-search-results">
        {isShowingRecent && items.length > 0 && <div className={classes.sectionLabel}>{m.chat.search.recent}</div>}
        {items.map((item, index) => (
          <UnstyledButton
            key={item.conversationId}
            className={classes.result}
            data-active={index === activeIndex || undefined}
            onMouseEnter={() => setActiveIndex(index)}
            onClick={() => open(item)}
          >
            <div className={classes.resultHeader}>
              <span className={classes.resultTitle}>{item.title}</span>
              <span className={classes.resultDate}>{formatShortDate(item.updatedAt)}</span>
            </div>
            {item.snippet && <Snippet parts={item.snippet} />}
          </UnstyledButton>
        ))}
        {!isShowingRecent && !isWaiting && items.length === 0 && (
          <div className={classes.empty}>{m.chat.search.noResults(query.trim())}</div>
        )}
        {isShowingRecent && items.length === 0 && <div className={classes.empty}>{m.chat.conversationsEmpty}</div>}
      </div>
      <div className={classes.footer}>
        <span>
          <kbd>↑</kbd> <kbd>↓</kbd> {m.chat.search.navigate}
        </span>
        <span>
          <kbd>Enter</kbd> {m.chat.search.open}
        </span>
        <span>
          <kbd>Esc</kbd> {m.chat.search.close}
        </span>
      </div>
    </Stack>
  );
}

/** Busca em todas as conversas (título e mensagens), aberta por "Buscar chats" ou Ctrl+K. */
export function ConversationSearchModal() {
  const isOpen = useUiStore((s) => s.isSearchOpen);
  const closeSearch = useUiStore((s) => s.closeSearch);
  return (
    <Modal
      opened={isOpen}
      onClose={closeSearch}
      withCloseButton={false}
      size={640}
      radius="lg"
      yOffset="12vh"
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
      padding="md"
    >
      {isOpen && <SearchPanel onClose={closeSearch} />}
    </Modal>
  );
}
