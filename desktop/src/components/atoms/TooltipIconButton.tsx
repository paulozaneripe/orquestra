import { ActionIcon, Tooltip, type ActionIconProps } from '@mantine/core';
import { forwardRef, type MouseEventHandler, type ReactNode } from 'react';

interface TooltipIconButtonProps extends ActionIconProps {
  label: string;
  children: ReactNode;
  onClick?: MouseEventHandler<HTMLButtonElement>;
  testId?: string;
}

/** Botão de ícone com tooltip e rótulo acessível. Encaminha ref para servir de alvo de Menu/Popover. */
export const TooltipIconButton = forwardRef<HTMLButtonElement, TooltipIconButtonProps>(function TooltipIconButton(
  { label, children, onClick, testId, ...props },
  ref,
) {
  return (
    <Tooltip label={label} openDelay={400} withArrow>
      <ActionIcon
        ref={ref}
        variant="subtle"
        color="gray"
        size="lg"
        aria-label={label}
        data-testid={testId}
        onClick={onClick}
        className="no-drag"
        {...props}
      >
        {children}
      </ActionIcon>
    </Tooltip>
  );
});
