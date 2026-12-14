import { ActionIcon, Tooltip, type ActionIconProps } from '@mantine/core';
import { IconX } from '@tabler/icons-react';
import type { MouseEventHandler } from 'react';

import classes from './RemoveIconButton.module.css';

interface RemoveIconButtonProps extends Omit<ActionIconProps, 'children'> {
  /** Dica curta (ex.: "Remover da fila"). */
  label: string;
  /** Rótulo acessível com o que sai, quando a dica não basta (ex.: "Remover Testador da fila"). */
  ariaLabel?: string;
  onClick: MouseEventHandler<HTMLButtonElement>;
  testId?: string;
}

/**
 * Remover um item de uma lista (agente da fila, juiz do Revisor): o × no padrão dos botões pequenos de ícone (quadrado de
 * cantos arredondados, sem fundo), vermelho no hover.
 */
export function RemoveIconButton({ label, ariaLabel, onClick, testId, ...props }: RemoveIconButtonProps) {
  return (
    <Tooltip label={label} openDelay={300}>
      <ActionIcon
        variant="subtle"
        color="gray"
        size="sm"
        className={classes.remove}
        aria-label={ariaLabel ?? label}
        onClick={onClick}
        data-testid={testId}
        {...props}
      >
        <IconX size={14} />
      </ActionIcon>
    </Tooltip>
  );
}
