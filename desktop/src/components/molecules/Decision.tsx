import { IconArrowUpRight, IconCheck, IconRoute } from '@tabler/icons-react';
import type { KeyboardEvent, ReactNode } from 'react';
import type { RouteTurn } from '../../core/types';
import { useMessages } from '../../i18n';
import styles from './Decision.module.css';
import chat from '../organisms/MessageItem.module.css';

export function DecisionHeading({ title, done = false }: { title?: string; done?: boolean }) {
  const t = useMessages().runs.decision;
  return (
    <div className={styles.heading}>
      <span className={styles.mark}>
        <IconRoute size={16} />
      </span>
      <strong>{t.author}</strong>
      {title && <span className={styles.subtitle}>{title}</span>}
      {done && (
        <span className={styles.done}>
          <IconCheck size={14} />
          {t.answered}
        </span>
      )}
    </div>
  );
}

function navigate(e: KeyboardEvent<HTMLDivElement>) {
  if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) return;
  const items = Array.from(e.currentTarget.querySelectorAll('button:not(:disabled)')) as HTMLButtonElement[];
  const i = items.indexOf(e.target as HTMLButtonElement);
  if (i < 0) return;
  e.preventDefault();
  const next =
    e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 : (i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
  items[next].focus();
}
export function DecisionOptions({
  labels,
  selected,
  onChoose,
  describe,
}: {
  labels: string[];
  selected?: string;
  onChoose?: (i: number) => void;
  describe?: (i: number) => string;
}) {
  return (
    <div className={styles.options} onKeyDown={navigate}>
      {labels.map((label, i) => {
        const checked = label === selected;
        return (
          <button
            key={i}
            type="button"
            disabled={!onChoose}
            aria-pressed={onChoose ? undefined : checked}
            data-selected={checked || undefined}
            className={styles.option}
            data-testid={onChoose ? 'auto-routing-option-' + i : undefined}
            onClick={() => onChoose?.(i)}
            title={describe?.(i)}
          >
            <span className={styles.number}>{checked ? <IconCheck size={15} /> : i + 1}</span>
            <span>{label}</span>
            {onChoose && <IconArrowUpRight className={styles.arrow} size={17} />}
          </button>
        );
      })}
    </div>
  );
}

export function DecisionRecord({ turn, children }: { turn: RouteTurn; children?: ReactNode }) {
  return (
    <div className={styles.record} data-testid="decision-record">
      <DecisionHeading done />
      <div className={styles.summary}>
        <div className={styles.question}>{turn.question}</div>
        {turn.options.length > 0 && <DecisionOptions labels={turn.options} selected={turn.answer} />}
      </div>
      {turn.answer && (
        <div className={chat.userRow} data-testid="decision-answer">
          <div className={chat.userBubble}>{turn.answer}</div>
          {children}
        </div>
      )}
    </div>
  );
}
