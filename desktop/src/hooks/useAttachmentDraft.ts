import { useCallback, useEffect, useRef, useState } from 'react';

import { coreClient } from '../core/coreClient';
import { messages } from '../i18n';
import type { AttachmentInfo, AttachmentKind } from '../core/types';
import { errorMessage } from '../utils/errors';
import {
  formatFileSize,
  guessAttachmentKind,
  loadAttachmentLimits,
  readFileAsBase64,
  rememberAttachmentObjectUrl,
} from '../utils/attachments';
import { notifyError } from '../utils/notify';

export type DraftAttachmentStatus = 'uploading' | 'ready' | 'error';

/** Arquivo no compositor: enviado ao núcleo assim que entra, para a mensagem sair sem espera. */
export interface DraftAttachment {
  localId: string;
  name: string;
  sizeBytes: number;
  kind: AttachmentKind;
  /** Miniatura local das imagens (blob:). */
  previewUrl: string | null;
  status: DraftAttachmentStatus;
  info: AttachmentInfo | null;
  error: string | null;
}

export interface AttachmentDraft {
  items: DraftAttachment[];
  readyAttachments: AttachmentInfo[];
  /** Algum arquivo ainda subindo ou recusado: a mensagem espera (o usuário vê o motivo no próprio anexo). */
  isBlocked: boolean;
  addFiles: (files: File[]) => void;
  remove: (localId: string) => void;
  /** Tira do compositor os anexos que foram com a mensagem. */
  markSent: (sent: AttachmentInfo[]) => void;
  /** Tira todos do compositor, sem descartar nem apagar a miniatura (a mensagem foi para a fila e leva os anexos). */
  takeAll: () => DraftAttachment[];
  /** Devolve ao compositor anexos que saíram com `takeAll` (a mensagem da fila voltou para ser editada). */
  restore: (restored: DraftAttachment[]) => void;
}

let nextLocalId = 0;

function draftFor(file: File): DraftAttachment {
  const kind = guessAttachmentKind(file);
  return {
    localId: `draft-${++nextLocalId}`,
    name: file.name || messages().chat.attachments.defaultName,
    sizeBytes: file.size,
    kind,
    previewUrl: kind === 'image' ? URL.createObjectURL(file) : null,
    status: 'uploading',
    info: null,
    error: null,
  };
}

/** Anexos do compositor: leitura, envio ao núcleo, remoção e limpeza dos que nunca foram usados. */
export function useAttachmentDraft(): AttachmentDraft {
  const [items, setItems] = useState<DraftAttachment[]>([]);
  const itemsRef = useRef(items);
  itemsRef.current = items;

  const change = useCallback((localId: string, patch: Partial<DraftAttachment>) => {
    setItems((list) => list.map((item) => (item.localId === localId ? { ...item, ...patch } : item)));
  }, []);

  const upload = useCallback(
    async (file: File, draft: DraftAttachment, maxFileBytes: number) => {
      if (file.size > maxFileBytes) {
        change(draft.localId, { status: 'error', error: messages().chat.attachments.tooLarge(formatFileSize(maxFileBytes)) });
        return;
      }
      try {
        const info = await coreClient.addAttachment(draft.name, await readFileAsBase64(file));
        // Removido enquanto subia: o núcleo descarta o arquivo.
        if (!itemsRef.current.some((item) => item.localId === draft.localId)) {
          void coreClient.discardAttachment(info.id).catch(() => undefined);
          return;
        }
        change(draft.localId, { status: 'ready', info, kind: info.kind });
      } catch (error) {
        change(draft.localId, { status: 'error', error: errorMessage(error) });
      }
    },
    [change],
  );

  const addFiles = useCallback(
    (files: File[]) => {
      if (files.length === 0) return;
      void loadAttachmentLimits()
        .then((limits) => {
          const room = Math.max(0, limits.maxPerMessage - itemsRef.current.length);
          const texts = messages().chat.attachments;
          if (files.length > room) notifyError(texts.tooMany, texts.tooManyDetail(limits.maxPerMessage));
          const accepted = files.slice(0, room);
          const drafts = accepted.map(draftFor);
          itemsRef.current = [...itemsRef.current, ...drafts];
          setItems((list) => [...list, ...drafts]);
          accepted.forEach((file, index) => void upload(file, drafts[index], limits.maxFileBytes));
        })
        .catch((error) => notifyError(messages().chat.attachments.attachFailed, error));
    },
    [upload],
  );

  const remove = useCallback((localId: string) => {
    const item = itemsRef.current.find((i) => i.localId === localId);
    if (!item) return;
    if (item.info) void coreClient.discardAttachment(item.info.id).catch(() => undefined);
    if (item.previewUrl) URL.revokeObjectURL(item.previewUrl);
    setItems((list) => list.filter((i) => i.localId !== localId));
  }, []);

  const markSent = useCallback((sent: AttachmentInfo[]) => {
    const sentIds = new Set(sent.map((a) => a.id));
    for (const item of itemsRef.current) {
      if (item.info && sentIds.has(item.info.id) && item.previewUrl) rememberAttachmentObjectUrl(item.info.id, item.previewUrl);
    }
    setItems((list) => list.filter((i) => !(i.info && sentIds.has(i.info.id))));
  }, []);

  const takeAll = useCallback(() => {
    const taken = itemsRef.current;
    itemsRef.current = [];
    setItems([]);
    return taken;
  }, []);

  const restore = useCallback((restored: DraftAttachment[]) => {
    if (restored.length === 0) return;
    itemsRef.current = [...itemsRef.current, ...restored];
    setItems((list) => [...list, ...restored]);
  }, []);

  // Miniaturas que ficaram no compositor ao fechar a tela (as enviadas já saíram da lista).
  useEffect(
    () => () => {
      for (const item of itemsRef.current) if (item.previewUrl) URL.revokeObjectURL(item.previewUrl);
    },
    [],
  );

  const readyAttachments = items.flatMap((i) => (i.status === 'ready' && i.info ? [i.info] : []));
  const isBlocked = items.some((i) => i.status !== 'ready');
  return { items, readyAttachments, isBlocked, addFiles, remove, markSent, takeAll, restore };
}
