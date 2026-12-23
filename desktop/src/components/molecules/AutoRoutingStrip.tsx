import { Button, Text } from '@mantine/core';
import { IconArrowUp, IconPencil, IconRefresh, IconPlayerPlay } from '@tabler/icons-react';
import { DecisionHeading, DecisionOptions } from './Decision';
import { focusComposer } from '../../utils/composerFocus';
import classes from './Decision.module.css';
import { routeChoiceLabel } from '../../config/routing';
import type { AgentProfile, RouteOption } from '../../core/types';
import type { AutoRoutingFlow } from '../../hooks/useAutoRouting';
import { useMessages } from '../../i18n';

interface AutoRoutingStripProps {
  flow: Exclude<AutoRoutingFlow, { phase: 'routing' }>;
  agents: AgentProfile[];
  onCancel: () => void;
  onRetry: () => void;
  onChoose: (option: RouteOption) => void;
  onConfirm: () => void;
  /** Depois do erro: o pedido vai pela fila inteira, sem perguntar de novo. */
  onSendToWholeQueue: () => void;
}

export function AutoRoutingStrip({ flow, agents, onCancel, onRetry, onChoose, onConfirm, onSendToWholeQueue }: AutoRoutingStripProps) {
  const m = useMessages().runs;
  const t = m.autoRouting;
  const title =
    flow.phase === 'clarify' ? t.clarifyTitle : flow.phase === 'failed' ? t.failedTitle : routeChoiceLabel(flow.choice, agents, m);
  const question = flow.phase === 'clarify' ? flow.question : flow.phase === 'failed' ? flow.error : t.confirmDescription;
  return (
    <section className={classes.section} aria-label={title} data-testid="auto-routing" data-phase={flow.phase}>
      <DecisionHeading title={title} />
      <div className={classes.panel}>
        <div className={classes.question} aria-live="polite">
          {question}
        </div>
        {flow.phase === 'clarify' && (
          <DecisionOptions
            labels={flow.options.map((o) => o.label)}
            onChoose={(i) => onChoose(flow.options[i])}
            describe={(i) => routeChoiceLabel(flow.options[i].choice, agents, m)}
          />
        )}
        {flow.phase === 'confirm' && flow.reason && (
          <Text size="sm" c="dimmed" mt={6}>
            {flow.reason}
          </Text>
        )}
        <div className={classes.footer}>
          {flow.phase === 'clarify' && (
            <Button
              size="xs"
              variant="light"
              leftSection={<IconPencil size={15} />}
              onClick={() => focusComposer()}
              data-testid="auto-routing-write"
            >
              {m.decision.write}
            </Button>
          )}
          {flow.phase === 'failed' && (
            <>
              <Button size="xs" variant="light" leftSection={<IconRefresh size={15} />} onClick={onRetry} data-testid="auto-routing-retry">
                {t.retry}
              </Button>
              <Button
                size="xs"
                variant="default"
                leftSection={<IconArrowUp size={15} />}
                onClick={onSendToWholeQueue}
                data-testid="auto-routing-whole"
              >
                {m.routeTarget.wholeQueue}
              </Button>
            </>
          )}
          <Button size="xs" variant="subtle" ml="auto" color="gray" onClick={onCancel} data-testid="auto-routing-cancel">
            {t.cancel}
          </Button>
          {flow.phase === 'confirm' && (
            <Button size="xs" leftSection={<IconPlayerPlay size={15} />} onClick={onConfirm} data-testid="auto-routing-start">
              {t.start}
            </Button>
          )}
        </div>
      </div>
    </section>
  );
}
