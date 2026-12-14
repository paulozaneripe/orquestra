import { Text } from '@mantine/core';
import { useEffect, useState } from 'react';

import type { ChatActivity } from '../../core/types';
import { intlLocale, useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { WorkingDots } from '../atoms/WorkingDots';
import classes from './WorkingStatusLine.module.css';

const SECOND_MS = 1000;

/** Segundos desde o início, atualizados a cada segundo. */
function useElapsedSeconds(startedAt: string): number {
  const started = Date.parse(startedAt);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), SECOND_MS);
    return () => window.clearInterval(timer);
  }, []);
  return Math.max(0, Math.floor((now - started) / SECOND_MS));
}

/** Embaixo da resposta em andamento: há quanto tempo a IA trabalha, os tokens gerados e o que ela está fazendo agora. */
export function WorkingStatusLine({ messageId, startedAt }: { messageId: string; startedAt: string }) {
  const m = useMessages();
  const t = m.chat.working;
  const progress = useChatStore((s) => s.progressByMessage[messageId]);
  const elapsed = useElapsedSeconds(startedAt);
  const activity: ChatActivity = progress?.activity ?? { kind: 'thinking', detail: null };
  const tokens = progress?.outputTokens;
  const parts = [t.elapsed(Math.floor(elapsed / 60), elapsed % 60)];
  if (tokens) parts.push(t.tokens(tokens.toLocaleString(intlLocale())));
  const activityLabel = t.activity[activity.kind](activity.detail);

  return (
    <div className={classes.line} role="status" data-testid="working-status" data-activity={activity.kind}>
      <WorkingDots />
      <Text component="span" size="sm" className={classes.text}>
        <span className={classes.meta}>{`${parts.join(' · ')} · `}</span>
        <span className={classes.activity} title={activityLabel}>
          {activityLabel}
        </span>
      </Text>
    </div>
  );
}
