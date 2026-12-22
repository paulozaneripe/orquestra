import { ActionIcon, Group, Text } from '@mantine/core';
import { IconArrowRight, IconHandStop, IconMinus, IconPlus } from '@tabler/icons-react';

import { MAX_UNATTENDED_RETURNS, MIN_UNATTENDED_RETURNS } from '../../config/queueFlow';
import { useMessages } from '../../i18n';
import classes from './UnattendedReturnsSetting.module.css';

interface UnattendedReturnsSettingProps {
  value: number;
  onChange: (value: number) => void;
}

/** Quantas vezes seguidas a fila refaz o trabalho sem o usuário, com a trilha do que acontece até ela esperar a decisão dele. */
export function UnattendedReturnsSetting({ value, onChange }: UnattendedReturnsSettingProps) {
  const t = useMessages().runs.queueFlow.unattendedReturns;
  return (
    <div className={classes.setting}>
      <Group justify="space-between" wrap="nowrap" gap="md">
        <div>
          <Text size="sm" fw={500}>
            {t.label}
          </Text>
          <Text size="xs" c="dimmed" mt={2}>
            {t.description}
          </Text>
        </div>
        <Group gap={4} wrap="nowrap" role="group" aria-label={t.label}>
          <ActionIcon
            variant="default"
            aria-label={t.decrease}
            disabled={value <= MIN_UNATTENDED_RETURNS}
            onClick={() => onChange(value - 1)}
            data-testid="queue-unattended-returns-decrease"
          >
            <IconMinus size={14} />
          </ActionIcon>
          <Text size="sm" fw={600} w={26} ta="center" aria-live="polite" data-testid="queue-unattended-returns">
            {value}
          </Text>
          <ActionIcon
            variant="default"
            aria-label={t.increase}
            disabled={value >= MAX_UNATTENDED_RETURNS}
            onClick={() => onChange(value + 1)}
            data-testid="queue-unattended-returns-increase"
          >
            <IconPlus size={14} />
          </ActionIcon>
        </Group>
      </Group>
      <div className={classes.trail} aria-hidden="true" data-testid="queue-unattended-trail">
        <span>{t.redo}</span>
        {Array.from({ length: value }, (_, index) => (
          <span key={index} className={classes.attempt}>
            {index + 1}
          </span>
        ))}
        <IconArrowRight size={14} />
        <span className={classes.decision}>
          <IconHandStop size={14} />
          {t.youDecide}
        </span>
      </div>
    </div>
  );
}
