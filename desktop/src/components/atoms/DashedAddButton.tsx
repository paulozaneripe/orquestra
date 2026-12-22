import { UnstyledButton, type UnstyledButtonProps } from '@mantine/core';
import { IconPlus } from '@tabler/icons-react';
import { forwardRef } from 'react';

import classes from './DashedAddButton.module.css';

interface DashedAddButtonProps extends UnstyledButtonProps {
  label: string;
  onClick: () => void;
  'data-testid'?: string;
}

/** Somar um item no fim de uma lista: tracejado, na largura dela e na altura dos campos compactos. */
export const DashedAddButton = forwardRef<HTMLButtonElement, DashedAddButtonProps>(({ label, className, ...props }, ref) => (
  // O Popover.Target passa a própria classe para o botão que abre o menu: as duas valem.
  <UnstyledButton ref={ref} className={`${classes.button} ${className ?? ''}`} {...props}>
    <IconPlus size={13} />
    {label}
  </UnstyledButton>
));
DashedAddButton.displayName = 'DashedAddButton';
