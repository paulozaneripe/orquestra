import { Box } from '@mantine/core';
import type { ReactNode } from 'react';

interface CircleIconProps {
  size: number;
  /** Cor do círculo. */
  background: string;
  /** Cor do glifo (herdada como `currentColor`). */
  color?: string;
  /** Contorno sutil para fundos escuros que se confundiriam com o cartão nos temas escuros. */
  outlined?: boolean;
  label?: string;
  children: ReactNode;
}

/** Glifo centralizado sobre um círculo colorido: base dos ícones de provedores, integrações MCP e Git. */
export function CircleIcon({ size, background, color = '#FFFFFF', outlined = false, label, children }: CircleIconProps) {
  return (
    <Box
      role={label ? 'img' : undefined}
      aria-label={label}
      style={{
        width: size,
        height: size,
        flexShrink: 0,
        borderRadius: '50%',
        background,
        color,
        boxShadow: outlined ? 'inset 0 0 0 1px var(--o-border)' : undefined,
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}
    >
      {children}
    </Box>
  );
}
