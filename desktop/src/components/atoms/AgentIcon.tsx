import { Box } from '@mantine/core';
import { IconRobot } from '@tabler/icons-react';

import { findAgentGlyph } from '../../config/agentAppearance';
import type { AgentAppearance } from '../../core/types';

interface AgentIconProps {
  appearance: AgentAppearance;
  size?: number;
  /** Puxa o selo para dentro (px a partir do canto), para não encostar numa borda em volta do ícone. */
  badgeInset?: number;
  /** Contorno fino do selo na cor do fundo, separando-o do robô. */
  badgeOutline?: string;
}

/** Robô do Orquestra com um selo colorido que indica a função do agente. */
export function AgentIcon({ appearance, size = 20, badgeInset = 0, badgeOutline }: AgentIconProps) {
  const Glyph = findAgentGlyph(appearance.glyph)?.icon;
  const badgeSize = Math.round(size * 0.54);
  return (
    <Box pos="relative" w={size} h={size} style={{ flexShrink: 0 }} aria-hidden>
      <IconRobot size={Math.round(size * 0.92)} style={{ display: 'block', marginLeft: -Math.round(size * 0.08) }} />
      <Box
        pos="absolute"
        right={badgeInset}
        bottom={badgeInset}
        w={badgeSize}
        h={badgeSize}
        bg={appearance.color}
        c="#FFFFFF"
        style={{
          borderRadius: '50%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          boxShadow: badgeOutline ? `0 0 0 1.5px ${badgeOutline}` : undefined,
        }}
      >
        {Glyph && <Glyph size={Math.round(badgeSize * 0.72)} stroke={2.75} style={{ display: 'block' }} />}
      </Box>
    </Box>
  );
}
