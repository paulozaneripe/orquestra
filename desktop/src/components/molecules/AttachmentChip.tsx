import { ActionIcon, Box, Loader, Text, Tooltip, VisuallyHidden } from '@mantine/core';
import { IconAlertTriangle, IconFileText, IconFileTypePdf, IconPhoto, IconX } from '@tabler/icons-react';

import type { AttachmentKind } from '../../core/types';
import type { DraftAttachment } from '../../hooks/useAttachmentDraft';
import { useMessages } from '../../i18n';
import { formatFileSize } from '../../utils/attachments';
import classes from './AttachmentChip.module.css';
import { ImagePreviewModal, useImagePreview } from './ImagePreviewModal';

const KIND_ICON: Record<AttachmentKind, typeof IconPhoto> = { image: IconPhoto, pdf: IconFileTypePdf, text: IconFileText };

/** Ícone ou miniatura do arquivo. O compositor amplia só as imagens do rascunho. */
export function AttachmentThumb({ kind, previewUrl }: { kind: AttachmentKind; previewUrl: string | null }) {
  const Icon = KIND_ICON[kind];
  if (previewUrl) return <img src={previewUrl} alt="" className={classes.thumb} />;
  return (
    <Box className={classes.icon} data-kind={kind}>
      <Icon size={18} />
    </Box>
  );
}

/** Anexo no compositor: miniatura, nome, tamanho e estado do envio ao núcleo. A imagem abre grande no clique. */
export function AttachmentChip({ attachment, onRemove }: { attachment: DraftAttachment; onRemove: () => void }) {
  const m = useMessages();
  const { name, sizeBytes, kind, previewUrl, status, error } = attachment;
  const preview = useImagePreview();
  const detail =
    status === 'uploading' ? m.chat.attachments.uploading : status === 'error' ? m.chat.attachments.failed : formatFileSize(sizeBytes);
  const chip = (
    <Box className={classes.chip} data-kind={kind} data-status={status} data-testid="attachment-chip">
      <Box className={classes.media}>
        {previewUrl ? (
          <button
            type="button"
            className={classes.thumbButton}
            onClick={preview.open}
            title={error ? undefined : name + ' · ' + detail}
            aria-label={m.chat.attachments.enlarge(name)}
            data-testid="attachment-preview"
          >
            <AttachmentThumb kind={kind} previewUrl={previewUrl} />
          </button>
        ) : (
          <AttachmentThumb kind={kind} previewUrl={previewUrl} />
        )}
        {status === 'uploading' && (
          <Box className={classes.overlay}>
            <Loader size={14} color="white" />
          </Box>
        )}
        {status === 'error' && (
          <Box className={classes.overlay} data-error>
            <IconAlertTriangle size={16} />
          </Box>
        )}
      </Box>
      {kind === 'image' ? (
        <VisuallyHidden aria-live="polite">
          {name} · {error ?? detail}
        </VisuallyHidden>
      ) : (
        <Box className={classes.details} title={error ? undefined : name} aria-live="polite">
          <Text size="xs" fw={600} lineClamp={2} className={classes.name}>
            {name}
          </Text>
          <Text size="xs" c={status === 'error' ? 'red' : 'dimmed'}>
            {detail}
          </Text>
        </Box>
      )}
      <ActionIcon
        type="button"
        data-testid="attachment-remove"
        size={20}
        radius="xl"
        variant="filled"
        color="dark"
        className={classes.remove}
        onClick={onRemove}
        aria-label={m.chat.attachments.remove(name)}
      >
        <IconX size={12} />
      </ActionIcon>
      {previewUrl && (
        <ImagePreviewModal url={previewUrl} name={name} opened={preview.isOpen} origin={preview.origin} onClose={preview.close} />
      )}
    </Box>
  );
  if (!error) return chip;
  return (
    <Tooltip label={error} multiline maw={320} withArrow color="red">
      {chip}
    </Tooltip>
  );
}
