import { Group } from '@mantine/core';
import { IconCheck, IconCopy } from '@tabler/icons-react';
import { useEffect, useState } from 'react';

import type { AttachmentInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { copyMessageWithAttachments } from '../../utils/messageClipboard';
import { notifyError } from '../../utils/notify';
import { TooltipIconButton } from '../atoms/TooltipIconButton';

const COPIED_FEEDBACK_MS = 1500;

/** Ações da mensagem. Copiar leva o texto e, nas mensagens do usuário, os anexos junto. */
export function MessageActions({ content, attachments = [] }: { content: string; attachments?: AttachmentInfo[] }) {
  const m = useMessages();
  const [isCopied, setIsCopied] = useState(false);

  useEffect(() => {
    if (!isCopied) return;
    const timer = window.setTimeout(() => setIsCopied(false), COPIED_FEEDBACK_MS);
    return () => window.clearTimeout(timer);
  }, [isCopied]);

  const copy = async () => {
    try {
      if (attachments.length > 0) await copyMessageWithAttachments(content, attachments);
      else await navigator.clipboard.writeText(content);
      setIsCopied(true);
    } catch (error) {
      notifyError(m.chat.message.copyFailed, error);
    }
  };

  return (
    <Group gap={2}>
      <TooltipIconButton
        label={isCopied ? m.common.actions.copied : m.common.actions.copy}
        size="md"
        onClick={() => void copy()}
        testId="copy-message"
      >
        {isCopied ? <IconCheck size={16} /> : <IconCopy size={16} />}
      </TooltipIconButton>
    </Group>
  );
}
