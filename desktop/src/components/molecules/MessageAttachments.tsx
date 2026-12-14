import { Box, Skeleton, Text } from '@mantine/core';
import { useEffect, useState } from 'react';

import type { AttachmentInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { attachmentObjectUrl, formatFileSize } from '../../utils/attachments';
import { AttachmentThumb } from './AttachmentChip';
import { ImagePreviewModal } from './ImagePreviewModal';
import classes from './MessageAttachments.module.css';

/** Endereço local da imagem, buscado no núcleo só quando a mensagem aparece na tela. */
function useAttachmentUrl(attachment: AttachmentInfo): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let isCurrent = true;
    attachmentObjectUrl(attachment)
      .then((value) => isCurrent && setUrl(value))
      .catch(() => undefined);
    return () => {
      isCurrent = false;
    };
  }, [attachment]);
  return url;
}

function ImageAttachment({ attachment }: { attachment: AttachmentInfo }) {
  const m = useMessages();
  const url = useAttachmentUrl(attachment);
  const [isOpen, setIsOpen] = useState(false);
  if (!url) return <Skeleton className={classes.image} w={160} h={120} />;
  return (
    <>
      <button
        type="button"
        className={classes.imageButton}
        onClick={() => setIsOpen(true)}
        aria-label={m.chat.attachments.enlarge(attachment.name)}
      >
        <img src={url} alt={attachment.name} className={classes.image} />
      </button>
      <ImagePreviewModal url={url} name={attachment.name} opened={isOpen} onClose={() => setIsOpen(false)} />
    </>
  );
}

function FileAttachment({ attachment }: { attachment: AttachmentInfo }) {
  const m = useMessages();
  return (
    <Box className={classes.file}>
      <AttachmentThumb kind={attachment.kind} previewUrl={null} />
      <Box miw={0}>
        <Text size="sm" fw={500} truncate c="var(--o-text)">
          {attachment.name}
        </Text>
        <Text size="xs" c="dimmed">
          {m.chat.attachments.kind[attachment.kind]} · {formatFileSize(attachment.sizeBytes)}
        </Text>
      </Box>
    </Box>
  );
}

/** Arquivos enviados com a mensagem do usuário: imagens em miniatura (clique amplia) e os demais como cartão. */
export function MessageAttachments({ attachments }: { attachments: AttachmentInfo[] }) {
  return (
    <Box className={classes.list} data-testid="message-attachments">
      {attachments.map((attachment) =>
        attachment.kind === 'image' ? (
          <ImageAttachment key={attachment.id} attachment={attachment} />
        ) : (
          <FileAttachment key={attachment.id} attachment={attachment} />
        ),
      )}
    </Box>
  );
}
