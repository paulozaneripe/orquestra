import { Group, SegmentedControl, Text, Tooltip } from '@mantine/core';
import { IconInfoCircle } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import type { QueueFlowChoice } from '../../config/queueFlow';
import classes from './QueueFlowStop.module.css';

/** Altura da parada na linha do tempo do editor, com o espaço até o próximo agente. */
export const QUEUE_FLOW_STOP_HEIGHT = 86;

interface QueueFlowStopProps<T extends string> {
  icon: ReactNode;
  label: string;
  /** Detalhe que não cabe na parada, num ícone de informação ao lado do nome. */
  info?: string;
  order: T[];
  choices: Record<T, QueueFlowChoice>;
  value: T;
  onChange: (value: T) => void;
  testId: string;
}

/** Onde a fila para e espera o usuário, entre dois agentes: as opções lado a lado e a frase da escolhida embaixo. */
export function QueueFlowStop<T extends string>({ icon, label, info, order, choices, value, onChange, testId }: QueueFlowStopProps<T>) {
  return (
    <div data-testid={testId} data-value={value}>
      <Group gap={6} wrap="nowrap" className={classes.title}>
        {icon}
        <Text size="xs" fw={600}>
          {label}
        </Text>
        {info && (
          <Tooltip label={info} multiline w={280} openDelay={200}>
            <IconInfoCircle size={13} className={classes.info} aria-label={info} />
          </Tooltip>
        )}
      </Group>
      <SegmentedControl
        size="xs"
        radius="xl"
        withItemsBorders={false}
        value={value}
        onChange={(next) => onChange(next as T)}
        data={order.map((option) => ({
          value: option,
          label: <span data-testid={`${testId}-${option}`}>{choices[option].label}</span>,
        }))}
        classNames={{ root: classes.options, indicator: classes.indicator, label: classes.label }}
      />
      <Text size="xs" c="dimmed" mt={4} truncate="end">
        {choices[value].description}
      </Text>
    </div>
  );
}
