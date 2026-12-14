import claudeLogo from '@lobehub/icons-static-svg/icons/claude-color.svg?raw';
import openAiLogo from '@lobehub/icons-static-svg/icons/openai.svg?raw';
import { IconCpu, IconWand } from '@tabler/icons-react';

import { useMessages } from '../../i18n';
import { CircleIcon } from './CircleIcon';
import { VectorGlyph } from './VectorGlyph';

/**
 * Identidade visual por provedor: logo oficial (LobeHub Icons, MIT), em SVG vetorial branco, sobre um círculo na cor da marca.
 * Chaves = ids de provedor do núcleo (contrato).
 */
const PROVIDER_VISUALS: Record<string, { logo: string; color: string; label: string }> = {
  anthropic: { logo: claudeLogo, color: '#D97757', label: 'Claude' },
  openai: { logo: openAiLogo, color: '#10A37F', label: 'OpenAI' },
};

const LOGO_SCALE = 0.62;

/** Arredonda para o par mais próximo: círculo e logo pares deixam a mesma sobra dos dois lados (centro exato). */
const toEven = (value: number) => Math.max(2, Math.round(value / 2) * 2);

interface ProviderIconProps {
  providerId: string | null | undefined;
  size?: number;
}

export function ProviderIcon({ providerId, size: requestedSize = 24 }: ProviderIconProps) {
  const m = useMessages();
  const visual = PROVIDER_VISUALS[providerId ?? ''];
  const size = toEven(requestedSize);
  const glyphSize = toEven(size * LOGO_SCALE);

  // SVG embutido (não máscara/imagem): os SVGs da LobeHub declaram 1em, o que fazia o navegador rasterizar a 16px.
  const glyph = visual ? (
    <VectorGlyph svg={visual.logo} size={glyphSize} />
  ) : providerId === 'demo' ? (
    <IconWand size={glyphSize} stroke={2} style={{ display: 'block' }} />
  ) : (
    <IconCpu size={glyphSize} stroke={2} style={{ display: 'block' }} />
  );

  return (
    <CircleIcon
      size={size}
      label={visual?.label ?? providerId ?? m.chat.provider}
      background={visual?.color ?? 'var(--o-accent)'}
      // Sem marca (demo): usa o destaque do tema e o contraste automático do Mantine (texto claro ou escuro).
      color={visual ? '#FFFFFF' : 'var(--mantine-primary-color-contrast)'}
    >
      {glyph}
    </CircleIcon>
  );
}
