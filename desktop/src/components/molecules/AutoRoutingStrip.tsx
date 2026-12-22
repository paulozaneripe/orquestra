import { Button, Group, Loader, Stack, Text } from '@mantine/core';
import { IconAlertTriangle, IconHelpCircle, IconListNumbers, IconPlayerPlay, IconRefresh, IconRoute, IconX } from '@tabler/icons-react';

import { routeChoiceLabel } from '../../config/routing';
import type { AgentProfile, RouteOption } from '../../core/types';
import type { AutoRoutingFlow } from '../../hooks/useAutoRouting';
import { useMessages } from '../../i18n';
import classes from './RunActionStrip.module.css';

interface AutoRoutingStripProps {
  flow: AutoRoutingFlow;
  agents: AgentProfile[];
  onCancel: () => void;
  onRetry: () => void;
  onChoose: (option: RouteOption) => void;
  onConfirm: () => void;
  /** Depois do erro: o pedido vai pela fila inteira, sem perguntar de novo. */
  onSendToWholeQueue: () => void;
}

/** Faixa acima do campo enquanto a escolha automática decide, pergunta, espera o Começar ou falhou: nada começou ainda. */
export function AutoRoutingStrip({ flow, agents, onCancel, onRetry, onChoose, onConfirm, onSendToWholeQueue }: AutoRoutingStripProps) {
  const m = useMessages().runs;
  const t = m.autoRouting;
  const cancelButton = (
    <Button
      size="compact-sm"
      variant="subtle"
      color="gray"
      leftSection={<IconX size={14} />}
      onClick={onCancel}
      data-testid="auto-routing-cancel"
    >
      {t.cancel}
    </Button>
  );

  if (flow.phase === 'routing')
    return (
      <Group className={classes.strip} gap={8} wrap="nowrap" data-testid="auto-routing" data-phase="routing">
        <Loader size={14} />
        <Text size="xs" className={classes.text}>
          {t.identifying}
        </Text>
        <Group gap={6} wrap="nowrap" ml="auto">
          {cancelButton}
        </Group>
      </Group>
    );

  if (flow.phase === 'clarify')
    return (
      <Stack className={classes.strip} data-kind="plan" gap={6} data-testid="auto-routing" data-phase="clarify">
        <Group gap={8} wrap="nowrap">
          <IconHelpCircle size={15} className={classes.icon} />
          <Text size="xs" className={classes.text}>
            <b>{t.clarifyTitle}</b> · {flow.question}
          </Text>
        </Group>
        <Group gap={6}>
          {flow.options.map((option, index) => (
            <Button
              key={`${option.label}-${index}`}
              size="compact-sm"
              variant="light"
              title={routeChoiceLabel(option.choice, agents, m)}
              onClick={() => onChoose(option)}
              data-testid={`auto-routing-option-${index}`}
            >
              {option.label}
            </Button>
          ))}
          {cancelButton}
        </Group>
      </Stack>
    );

  if (flow.phase === 'confirm')
    return (
      <Group className={classes.strip} data-kind="plan" gap={8} wrap="nowrap" data-testid="auto-routing" data-phase="confirm">
        <IconRoute size={15} className={classes.icon} />
        <Text size="xs" className={classes.text} title={flow.reason}>
          <b>{t.confirmTitle(routeChoiceLabel(flow.choice, agents, m))}</b> · {t.confirmDescription}
        </Text>
        <Group gap={6} wrap="nowrap" ml="auto">
          {cancelButton}
          <Button size="compact-sm" leftSection={<IconPlayerPlay size={14} />} onClick={onConfirm} data-testid="auto-routing-start">
            {t.start}
          </Button>
        </Group>
      </Group>
    );

  return (
    <Stack className={classes.strip} data-kind="failure" gap={6} data-testid="auto-routing" data-phase="failed">
      <Group gap={8} wrap="nowrap">
        <IconAlertTriangle size={15} className={classes.icon} />
        <Text size="xs" className={classes.text} title={flow.error}>
          <b>{t.failedTitle}</b> · {flow.error}
        </Text>
      </Group>
      <Group gap={6}>
        <Button
          size="compact-sm"
          variant="light"
          leftSection={<IconListNumbers size={14} />}
          onClick={onSendToWholeQueue}
          data-testid="auto-routing-whole"
        >
          {m.routeTarget.wholeQueue}
        </Button>
        <Button
          size="compact-sm"
          variant="light"
          leftSection={<IconRefresh size={14} />}
          onClick={onRetry}
          data-testid="auto-routing-retry"
        >
          {t.retry}
        </Button>
        {cancelButton}
      </Group>
    </Stack>
  );
}
