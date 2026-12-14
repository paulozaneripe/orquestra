import { Box } from '@mantine/core';

import type { ThemePalette } from '../../theme/themes';

interface ThemeSwatchProps {
  palette: ThemePalette;
  height?: number;
  /** Miniatura pequena (menu de tema do cabeçalho): menos traços e espaçamentos menores, para caber na altura. */
  isMini?: boolean;
}

/** Miniatura do tema: barra lateral, área principal e cor de destaque. */
export function ThemeSwatch({ palette, height = 44, isMini = false }: ThemeSwatchProps) {
  const sidebarLines = isMini ? ['80%', '60%'] : ['80%', '60%', '70%'];
  const line = isMini ? 3 : 4;
  return (
    <Box
      h={height}
      style={{
        display: 'flex',
        borderRadius: isMini ? 6 : 10,
        overflow: 'hidden',
        border: `1px solid ${palette.border}`,
      }}
    >
      <Box w="28%" bg={palette.sidebar} style={{ display: 'flex', flexDirection: 'column', gap: line, padding: isMini ? 4 : 7 }}>
        {sidebarLines.map((width) => (
          <Box key={width} h={line} w={width} bg={palette.textDimmed} style={{ borderRadius: 3, opacity: 0.45 }} />
        ))}
      </Box>
      <Box
        style={{
          flex: 1,
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'center',
          gap: isMini ? 3 : 5,
          padding: isMini ? 5 : 8,
        }}
        bg={palette.main}
      >
        <Box h={isMini ? 4 : 7} w="45%" bg={palette.bubble} style={{ borderRadius: 4, alignSelf: 'flex-end' }} />
        <Box h={line + 1} w="75%" bg={palette.textDimmed} style={{ borderRadius: 3, opacity: 0.6 }} />
        {!isMini && <Box h={5} w="55%" bg={palette.textDimmed} style={{ borderRadius: 3, opacity: 0.6 }} />}
        <Box h={isMini ? 4 : 6} w="30%" bg={palette.accent} style={{ borderRadius: 4 }} />
      </Box>
    </Box>
  );
}
