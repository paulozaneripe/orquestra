import { RingProgress, Stack, Text, Tooltip } from '@mantine/core';
import type { ReactNode } from 'react';

import { useMessages } from '../../i18n';
import { formatTokenCount } from '../../utils/tokens';

export interface ContextUsage {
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

const usedPercent = ({ usedTokens, contextWindow }: ContextUsage) =>
  contextWindow ? Math.min(100, ((usedTokens ?? 0) / contextWindow) * 100) : 0;

/** O uso em texto: o percentual (nulo sem a janela do modelo) e os tokens. */
function useUsageTexts() {
  const texts = useMessages().chat.contextRing;
  return (usage: ContextUsage) => {
    const { usedTokens, contextWindow } = usage;
    const used = usedTokens ?? 0;
    if (!contextWindow) return { value: null, detail: texts.unknownWindow(formatTokenCount(used)) };
    const percent = usedPercent(usage);
    const rounded = used > 0 && percent < 1 ? '<1' : String(Math.round(percent));
    return {
      value: usedTokens === null ? texts.empty : `${rounded}%`,
      detail: texts.ofTokens(formatTokenCount(used), formatTokenCount(contextWindow)),
    };
  };
}

function Ring({ percent, label, tooltip }: { percent: number; label: string; tooltip: ReactNode }) {
  return (
    <Tooltip withArrow openDelay={200} label={tooltip}>
      <div role="img" aria-label={label} data-testid="context-ring" style={{ display: 'flex', flexShrink: 0, padding: 4 }}>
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

/** Anel do uso da janela de contexto do modelo, com os números no tooltip. */
export function ContextRing(usage: ContextUsage) {
  const texts = useMessages().chat.contextRing;
  const { value, detail } = useUsageTexts()(usage);
  const headline = value === null ? texts.title : texts.usage(value);
  return (
    <Ring
      percent={usedPercent(usage)}
      label={`${headline}. ${detail}`}
      tooltip={
        <Stack gap={0}>
          <Text size="xs" fw={600}>
            {headline}
          </Text>
          <Text size="xs">{detail}</Text>
          <Text size="xs" c="dimmed">
            {usage.usedTokens === null ? texts.measuredEachResponse : texts.measuredLastResponse}
          </Text>
        </Stack>
      }
    />
  );
}

export interface JudgeContextUsage extends ContextUsage {
  key: string;
  /** Nome do modelo do juiz. */
  name: string;
}

/** Um anel só para o painel de juízes: mostra o juiz com mais contexto ocupado, e o tooltip lista o de cada um. */
export function JudgesContextRing({ judges }: { judges: JudgeContextUsage[] }) {
  const texts = useMessages().chat.contextRing;
  const usageTexts = useUsageTexts();
  const rows = judges.map((judge) => ({ ...judge, ...usageTexts(judge) }));
  return (
    <Ring
      percent={Math.max(0, ...judges.map(usedPercent))}
      label={`${texts.byJudge}. ${rows.map((r) => `${r.name}: ${r.value ?? r.detail}`).join('. ')}`}
      tooltip={
        <Stack gap={4} data-testid="judges-context">
          <Text size="xs" fw={600}>
            {texts.byJudge}
          </Text>
          {rows.map(({ key, name, value, detail }) => (
            <div key={key}>
              <Text size="xs">{value === null ? name : `${name}: ${value}`}</Text>
              <Text size="xs" c="dimmed">
                {detail}
              </Text>
            </div>
          ))}
          <Text size="xs" c="dimmed">
            {texts.fullestJudge}
          </Text>
        </Stack>
      }
    />
  );
}
