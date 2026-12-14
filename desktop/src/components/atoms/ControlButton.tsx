import { UnstyledButton, type UnstyledButtonProps } from '@mantine/core';
import { forwardRef, type MouseEventHandler, type ReactNode } from 'react';

import classes from './ControlButton.module.css';

interface ControlButtonProps extends UnstyledButtonProps {
  children: ReactNode;
  onClick?: MouseEventHandler<HTMLButtonElement>;
  testId?: string;
  'aria-label'?: string;
}

/** Botão discreto de texto da barra abaixo do compositor. Encaminha ref para servir de alvo de Menu/Popover. */
export const ControlButton = forwardRef<HTMLButtonElement, ControlButtonProps>(function ControlButton(
  { children, onClick, testId, className, ...props },
  ref,
) {
  return (
    <UnstyledButton ref={ref} className={`${classes.button} ${className ?? ''}`} onClick={onClick} data-testid={testId} {...props}>
      {children}
    </UnstyledButton>
  );
});
