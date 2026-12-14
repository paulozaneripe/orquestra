import { RingProgress, Stack, Text, Tooltip } from '@mantine/core';

import { useMessages } from '../../i18n';
import { formatTokenCount } from '../../utils/tokens';

interface ContextRingProps {
  /** Contexto ocupado depois da última resposta; nulo antes da primeira. */
  usedTokens: number | null;
  /** Janela do modelo selecionado; nula quando o provedor não informa. */
  contextWindow: number | null;
}

/** A partir daqui o anel muda de cor: a conversa está perto do limite do modelo. */
const WARNING_PERCENT = 70;
const CRITICAL_PERCENT = 90;

function ringColor(percent: number) {
  if (percent >= CRITICAL_PERCENT) return 'red';
  if (percent >= WARNING_PERCENT) return 'yellow';
  return 'var(--o-accent)';
}

/** Anel do uso da janela de contexto do modelo, com os números no tooltip. */
export function ContextRing({ usedTokens, contextWindow }: ContextRingProps) {
  const used = usedTokens ?? 0;
  const percent = contextWindow ? Math.min(100, (used / contextWindow) * 100) : 0;
  const roundedPercent = used > 0 && percent < 1 ? '<1' : String(Math.round(percent));

  const texts = useMessages().chat.contextRing;
  const headline = contextWindow ? texts.usage(usedTokens === null ? texts.empty : `${roundedPercent}%`) : texts.title;
  const detail = contextWindow
    ? texts.ofTokens(formatTokenCount(used), formatTokenCount(contextWindow))
    : texts.unknownWindow(formatTokenCount(used));
  const note = usedTokens === null ? texts.measuredEachResponse : texts.measuredLastResponse;

  return (
    <Tooltip
      withArrow
      openDelay={200}
      label={
        <Stack gap={0}>
          <Text size="xs" fw={600}>
            {headline}
          </Text>
          <Text size="xs">{detail}</Text>
          <Text size="xs" c="dimmed">
            {note}
          </Text>
        </Stack>
      }
    >
      <div role="img" aria-label={`${headline}. ${detail}`} data-testid="context-ring" style={{ display: 'flex', padding: 4 }}>
        <RingProgress
          size={22}
          thickness={3}
          roundCaps
          rootColor="var(--o-border)"
          sections={percent > 0 ? [{ value: Math.max(percent, 3), color: ringColor(percent) }] : []}
        />
      </div>
    </Tooltip>
  );
}
