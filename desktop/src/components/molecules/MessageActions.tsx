import { Group } from '@mantine/core';
import { useClipboard } from '@mantine/hooks';
import { IconCheck, IconCopy } from '@tabler/icons-react';

import { useMessages } from '../../i18n';
import { TooltipIconButton } from '../atoms/TooltipIconButton';

export function MessageActions({ content }: { content: string }) {
  const m = useMessages();
  const clipboard = useClipboard({ timeout: 1500 });
  return (
    <Group gap={2}>
      <TooltipIconButton
        label={clipboard.copied ? m.common.actions.copied : m.common.actions.copy}
        size="md"
        onClick={() => clipboard.copy(content)}
      >
        {clipboard.copied ? <IconCheck size={16} /> : <IconCopy size={16} />}
      </TooltipIconButton>
    </Group>
  );
}
