import { CheckIcon, ColorSwatch, Group, Tooltip } from '@mantine/core';

import type { AgentColor } from '../../config/agentAppearance';

interface ColorSwatchPickerProps {
  colors: AgentColor[];
  value: string;
  onChange: (color: string) => void;
  size?: number;
  testId?: string;
}

// Cada amostra é um <button>: sem zerar o fundo padrão do navegador, ele aparece na borda arredondada como um anel claro. As
// cores da paleta são opacas, então também saem o xadrez de transparência e a sombra interna do Mantine.
const SOLID_SWATCH_STYLES = { root: { background: 'transparent', padding: 0 }, alphaOverlay: { display: 'none' } };

/** Amostras de cor clicáveis, com o visto na escolhida (selo dos agentes e avatar de quem usa o Orquestra). */
export function ColorSwatchPicker({ colors, value, onChange, size = 26, testId }: ColorSwatchPickerProps) {
  const selected = value.toUpperCase();
  return (
    <Group gap={8} data-testid={testId}>
      {colors.map(({ value: color, label }) => (
        <Tooltip key={color} label={label} openDelay={300}>
          <ColorSwatch
            component="button"
            type="button"
            color={color}
            size={size}
            withShadow={false}
            styles={SOLID_SWATCH_STYLES}
            c="#FFFFFF"
            style={{ cursor: 'pointer' }}
            onClick={() => onChange(color)}
            aria-label={label}
            aria-pressed={color === selected}
          >
            {color === selected && <CheckIcon width={11} />}
          </ColorSwatch>
        </Tooltip>
      ))}
    </Group>
  );
}
