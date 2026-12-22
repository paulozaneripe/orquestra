import { ActionIcon, Group, Text, Tooltip } from '@mantine/core';
import { IconInfoCircle, type Icon } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import type { QueueFlowChoice } from '../../config/queueFlow';
import classes from './QueueFlowStop.module.css';

interface QueueFlowStopProps<T extends string> {
  icon: ReactNode;
  label: string;
  /** Detalhe que não cabe na parada, num ícone de informação ao lado do nome. */
  info?: string;
  order: T[];
  choices: Record<T, QueueFlowChoice>;
  /** O ícone de cada opção. */
  icons: Record<T, Icon>;
  /** A frase de cada opção: a da escolhida fica embaixo do nome, e todas aparecem na dica do ícone. */
  describe: (value: T) => string;
  value: T;
  onChange: (value: T) => void;
  testId: string;
}

/** Onde a fila para e espera o usuário, numa linha: o agente e a frase da escolha à esquerda, as opções em ícones à direita. */
export function QueueFlowStop<T extends string>({
  icon,
  label,
  info,
  order,
  choices,
  icons,
  describe,
  value,
  onChange,
  testId,
}: QueueFlowStopProps<T>) {
  return (
    <Group gap="sm" wrap="nowrap" className={classes.row} data-testid={testId} data-value={value}>
      {icon}
      <div className={classes.text}>
        <Group gap={6} wrap="nowrap">
          <Text size="sm" fw={500} truncate="end">
            {label}
          </Text>
          {info && (
            <Tooltip label={info} multiline w={280} openDelay={200}>
              <IconInfoCircle size={13} className={classes.info} aria-label={info} />
            </Tooltip>
          )}
        </Group>
        <Text size="xs" c="dimmed" truncate="end">
          {describe(value)}
        </Text>
      </div>
      <Group gap={2} wrap="nowrap" className={classes.options} role="radiogroup" aria-label={label}>
        {order.map((option) => {
          const OptionIcon: Icon = icons[option];
          const isChosen = option === value;
          return (
            <Tooltip
              key={option}
              label={
                <>
                  <b>{choices[option].label}</b>
                  <br />
                  {describe(option)}
                </>
              }
              multiline
              w={240}
              position="left"
              withArrow
              openDelay={150}
            >
              <ActionIcon
                variant={isChosen ? 'filled' : 'subtle'}
                color={isChosen ? undefined : 'gray'}
                size={28}
                radius="md"
                role="radio"
                aria-checked={isChosen}
                aria-label={choices[option].label}
                onClick={() => onChange(option)}
                data-testid={`${testId}-${option}`}
              >
                <OptionIcon size={16} />
              </ActionIcon>
            </Tooltip>
          );
        })}
      </Group>
    </Group>
  );
}
