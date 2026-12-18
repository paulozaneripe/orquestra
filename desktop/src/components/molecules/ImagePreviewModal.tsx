import { Modal, type MantineTransition } from '@mantine/core';
import { useState, type MouseEvent } from 'react';

import classes from './ImagePreviewModal.module.css';

/** Duração do zoom da miniatura até o centro (e de volta ao fechar). */
const ZOOM_DURATION_MS = 240;
/** Tamanho da imagem, em relação ao final, quando sai da miniatura. */
const ZOOM_START_SCALE = 0.12;

/**
 * Zoom a partir da miniatura clicada: a imagem nasce pequena no lugar dela e cresce até o centro da janela; ao fechar, faz o
 * caminho de volta. Sem a origem, cresce no próprio centro.
 */
function zoomFrom(origin: DOMRect | null): MantineTransition {
  if (!origin) return 'pop';
  const offsetX = origin.left + origin.width / 2 - window.innerWidth / 2;
  const offsetY = origin.top + origin.height / 2 - window.innerHeight / 2;
  return {
    in: { opacity: 1, transform: 'translate(0, 0) scale(1)' },
    out: { opacity: 0, transform: `translate(${offsetX}px, ${offsetY}px) scale(${ZOOM_START_SCALE})` },
    transitionProperty: 'transform, opacity',
  };
}

/** Abre a prévia guardando onde está a miniatura clicada, de onde sai (e para onde volta) o zoom. */
export function useImagePreview() {
  const [isOpen, setIsOpen] = useState(false);
  const [origin, setOrigin] = useState<DOMRect | null>(null);
  const open = (event: MouseEvent<HTMLElement>) => {
    setOrigin(event.currentTarget.getBoundingClientRect());
    setIsOpen(true);
  };
  return { isOpen, origin, open, close: () => setIsOpen(false) };
}

interface ImagePreviewModalProps {
  url: string;
  name: string;
  opened: boolean;
  /** Miniatura clicada (de `useImagePreview`): o zoom sai dela e volta para ela. */
  origin: DOMRect | null;
  onClose: () => void;
}

/**
 * A imagem anexada no tamanho dela, até o limite da janela (no campo do chat e nas mensagens enviadas): sem moldura, título
 * nem X, com zoom a partir da miniatura. O cursor de zoom out indica que um clique fecha, na imagem ou fora dela; o Esc
 * também.
 */
export function ImagePreviewModal({ url, name, opened, origin, onClose }: ImagePreviewModalProps) {
  return (
    <Modal
      opened={opened}
      onClose={onClose}
      size="auto"
      centered
      withCloseButton={false}
      aria-label={name}
      transitionProps={{ transition: zoomFrom(origin), duration: ZOOM_DURATION_MS, timingFunction: 'cubic-bezier(0.2, 0.8, 0.2, 1)' }}
      classNames={{ content: classes.content, overlay: classes.overlay, inner: classes.inner, body: classes.body }}
      data-testid="image-preview"
    >
      <img src={url} alt={name} className={classes.image} onClick={onClose} data-testid="image-preview-image" />
    </Modal>
  );
}
