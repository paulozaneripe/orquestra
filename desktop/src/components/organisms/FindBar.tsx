import { ActionIcon, Tooltip } from '@mantine/core';
import { IconChevronDown, IconChevronUp, IconX } from '@tabler/icons-react';
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from 'react';

import { useMessages } from '../../i18n';
import { useFindStore } from '../../stores/useFindStore';
import { FIND_IGNORE, FindSession, type FindState } from '../../utils/findInPage';
import classes from './FindBar.module.css';

/** Distância da barra até a borda da área e até o cabeçalho dela. */
const GAP_PX = 10;

/** Canto superior direito da área em uso, abaixo do cabeçalho dela (o da janela modal ou o do chat). */
function barPosition(area: HTMLElement): CSSProperties {
  const box = area.getBoundingClientRect();
  const header = area.querySelector('.mantine-Modal-header, [data-find-anchor]');
  const top = header ? header.getBoundingClientRect().bottom : box.top;
  return { top: top + GAP_PX, right: window.innerWidth - box.right + GAP_PX * 1.6 };
}

/** Localizar na página (Ctrl+F): montada só enquanto aberta, com a busca e os destaques vivos nesse tempo. */
export function FindBar() {
  const isOpen = useFindStore((s) => s.isOpen);
  return isOpen ? <OpenFindBar /> : null;
}

function OpenFindBar() {
  const t = useMessages().app.find;
  const close = useFindStore((s) => s.close);
  const focusRequest = useFindStore((s) => s.focusRequest);
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [state, setState] = useState<FindState>({ current: 0, total: 0 });
  const [session] = useState(() => new FindSession(setState));
  const [position, setPosition] = useState<CSSProperties>(() => barPosition(session.area));

  useEffect(() => () => session.dispose(), [session]);

  // A cada Ctrl+F (inclusive com a barra aberta): foco no campo, com o texto selecionado para trocar.
  useLayoutEffect(() => {
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [focusRequest]);

  // A área muda (uma janela abre ou fecha) e a janela muda de tamanho: a barra acompanha o canto dela.
  useEffect(() => {
    const place = () => {
      const next = barPosition(session.area);
      setPosition((current) => (current.top === next.top && current.right === next.right ? current : next));
    };
    const timer = window.setInterval(place, 300);
    window.addEventListener('resize', place);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('resize', place);
    };
  }, [session]);

  const search = (value: string) => {
    setQuery(value);
    session.search(value);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter') {
      event.preventDefault();
      if (event.shiftKey) session.previous();
      else session.next();
    } else if (event.key === 'Escape') {
      // Fecha só a busca: a janela modal por baixo continua aberta.
      event.preventDefault();
      event.stopPropagation();
      close();
    }
  };

  const hasMatches = state.total > 0;
  return (
    <>
      <div className={classes.bar} style={position} role="search" aria-label={t.ariaLabel} data-testid="find-bar" {...FIND_IGNORE}>
        <input
          ref={inputRef}
          className={classes.input}
          value={query}
          placeholder={t.placeholder}
          aria-label={t.placeholder}
          onChange={(event) => search(event.currentTarget.value)}
          onKeyDown={handleKeyDown}
          spellCheck={false}
          data-testid="find-input"
        />
        {query && (
          <span className={classes.count} data-testid="find-count">
            {state.current}/{state.total}
          </span>
        )}
        <span className={classes.separator} />
        <Tooltip label={t.previous} openDelay={300}>
          <ActionIcon
            variant="subtle"
            color="gray"
            size="sm"
            disabled={!hasMatches}
            onClick={() => session.previous()}
            aria-label={t.previous}
          >
            <IconChevronUp size={16} />
          </ActionIcon>
        </Tooltip>
        <Tooltip label={t.next} openDelay={300}>
          <ActionIcon variant="subtle" color="gray" size="sm" disabled={!hasMatches} onClick={() => session.next()} aria-label={t.next}>
            <IconChevronDown size={16} />
          </ActionIcon>
        </Tooltip>
        <Tooltip label={t.close} openDelay={300}>
          <ActionIcon variant="subtle" color="gray" size="sm" onClick={close} aria-label={t.close} data-testid="find-close">
            <IconX size={16} />
          </ActionIcon>
        </Tooltip>
      </div>
    </>
  );
}
