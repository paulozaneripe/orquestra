import { Modal } from '@mantine/core';

import classes from './ImagePreviewModal.module.css';

interface ImagePreviewModalProps {
  url: string;
  name: string;
  opened: boolean;
  onClose: () => void;
}

/** A imagem anexada no tamanho dela, até o limite da janela (no campo do chat e nas mensagens enviadas). */
export function ImagePreviewModal({ url, name, opened, onClose }: ImagePreviewModalProps) {
  return (
    <Modal
      opened={opened}
      onClose={onClose}
      size="auto"
      centered
      title={name}
      classNames={{ body: classes.body }}
      data-testid="image-preview"
    >
      <img src={url} alt={name} className={classes.image} />
    </Modal>
  );
}
