import { Box, Text } from '@mantine/core';
import { IconFileUpload } from '@tabler/icons-react';

import { useMessages } from '../../i18n';
import classes from './FileDropOverlay.module.css';

/** Aviso sobre a janela enquanto arquivos são arrastados. */
export function FileDropOverlay() {
  const m = useMessages();
  return (
    <Box className={classes.overlay} data-testid="file-drop-overlay">
      <Box className={classes.card}>
        <IconFileUpload size={40} stroke={1.5} />
        <Text fw={600} size="lg">
          {m.chat.attachments.dropTitle}
        </Text>
        <Text size="sm" c="dimmed">
          {m.chat.attachments.dropHint}
        </Text>
      </Box>
    </Box>
  );
}
