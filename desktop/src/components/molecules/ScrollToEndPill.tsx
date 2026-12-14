import { ActionIcon, Button } from '@mantine/core';
import { IconArrowDown } from '@tabler/icons-react';

import { WorkingDots } from '../atoms/WorkingDots';
import classes from './ScrollToEndPill.module.css';

interface ScrollToEndPillProps {
  label: string;
  title?: string;
  /** Distância do fim da área rolável (ex.: a altura do campo de mensagem que flutua sobre o chat). */
  bottom: number;
  /**
   * A IA está trabalhando: no lugar da pílula, um círculo com três pontos animados, que viram a seta para baixo ao passar o
   * mouse (o rótulo fica para leitores de tela).
   */
  isWorking?: boolean;
  onClick: () => void;
  testId: string;
}

/** Pílula "Ir ao fim" no meio da coluna, no chat e nas abas da conversa, enquanto o fim não estiver à vista. */
export function ScrollToEndPill({ label, title, bottom, isWorking = false, onClick, testId }: ScrollToEndPillProps) {
  if (isWorking)
    return (
      <ActionIcon
        className={classes.pill}
        style={{ bottom }}
        variant="default"
        radius="xl"
        size={34}
        onClick={onClick}
        aria-label={label}
        title={title ?? label}
        data-testid={testId}
        data-working
      >
        <span className={classes.dots}>
          <WorkingDots />
        </span>
        <IconArrowDown size={16} className={classes.arrow} aria-hidden="true" />
      </ActionIcon>
    );
  return (
    <Button
      className={classes.pill}
      style={{ bottom }}
      variant="default"
      radius="xl"
      size="compact-sm"
      leftSection={<IconArrowDown size={14} />}
      onClick={onClick}
      title={title}
      data-testid={testId}
    >
      {label}
    </Button>
  );
}
