import { coreClient } from '../core/coreClient';
import type { AttachmentInfo } from '../core/types';

/** Marca os anexos no HTML copiado de uma mensagem: colados no campo de mensagem, eles voltam a ser anexos. */
const ATTACHMENT_ATTRIBUTE = 'data-orquestra-attachment';
/** Mensagem copiada só com anexos: o texto da cópia (os nomes, para outros apps) não vai para o campo de mensagem. */
const ATTACHMENTS_ONLY_ATTRIBUTE = 'data-orquestra-attachments-only';

const escapeHtml = (text: string) =>
  text.replace(/[&<>"']/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char] ?? char);

/** Formatos de imagem que a área de transferência lê direto; os demais (WebP, GIF) passam para PNG antes. */
const CLIPBOARD_IMAGE_TYPES = ['image/png', 'image/jpeg'];

async function clipboardImageDataUrl(dataBase64: string, mediaType: string): Promise<string> {
  if (CLIPBOARD_IMAGE_TYPES.includes(mediaType)) return `data:${mediaType};base64,${dataBase64}`;
  const bitmap = await createImageBitmap(base64ToBlob(dataBase64, mediaType));
  const canvas = document.createElement('canvas');
  [canvas.width, canvas.height] = [bitmap.width, bitmap.height];
  canvas.getContext('2d')?.drawImage(bitmap, 0, 0);
  return canvas.toDataURL('image/png');
}

const base64ToBlob = (dataBase64: string, mediaType: string) =>
  new Blob([Uint8Array.from(atob(dataBase64), (char) => char.charCodeAt(0))], { type: mediaType });

/**
 * Copia a mensagem com os anexos. O texto vai como texto; o HTML leva o texto e os anexos (imagens no corpo, os demais
 * como link), para colar em outros apps e no campo de mensagem do Orquestra, onde eles voltam a ser anexos. A primeira
 * imagem também vai como imagem, para os apps que só colam imagem.
 */
export async function copyMessageWithAttachments(content: string, attachments: AttachmentInfo[]): Promise<void> {
  const files = await Promise.all(attachments.map((attachment) => coreClient.getAttachment(attachment.id)));
  const text = content || files.map((file) => file.name).join('\n');
  const body = content ? `<p>${escapeHtml(content).replace(/\n/g, '<br>')}</p>` : '';
  const parts = files.map(({ name, kind, mediaType, dataBase64 }) => {
    const source = `data:${mediaType};base64,${dataBase64}`;
    const marker = `${ATTACHMENT_ATTRIBUTE} data-name="${escapeHtml(name)}"`;
    return kind === 'image'
      ? `<p><img src="${source}" alt="${escapeHtml(name)}" ${marker}></p>`
      : `<p><a href="${source}" download="${escapeHtml(name)}" ${marker}>${escapeHtml(name)}</a></p>`;
  });
  const html = `<div${content ? '' : ` ${ATTACHMENTS_ONLY_ATTRIBUTE}`}>${body}${parts.join('')}</div>`;
  const firstImage = files.find((file) => file.kind === 'image');
  const imageDataUrl = firstImage && (await clipboardImageDataUrl(firstImage.dataBase64, firstImage.mediaType));
  await coreClient.writeClipboard({ text, html, imageDataUrl });
}

/** Mensagem copiada no Orquestra: os anexos de volta como arquivos e se o texto dela deve ser colado. */
export interface CopiedMessage {
  files: File[];
  hasText: boolean;
}

/** `null` quando o que se colou não é uma mensagem copiada no Orquestra. */
export function readCopiedMessage(clipboard: DataTransfer): CopiedMessage | null {
  const html = clipboard.getData('text/html');
  if (!html.includes(ATTACHMENT_ATTRIBUTE)) return null;
  const document = new DOMParser().parseFromString(html, 'text/html');
  const elements = Array.from(document.querySelectorAll<HTMLElement>(`[${ATTACHMENT_ATTRIBUTE}]`));
  const files = elements.flatMap((element) => {
    const source = element.getAttribute('src') ?? element.getAttribute('href') ?? '';
    const match = /^data:([^;,]*);base64,(.*)$/s.exec(source);
    if (!match) return [];
    const name = element.dataset.name || 'anexo';
    return [new File([base64ToBlob(match[2], match[1])], name, { type: match[1] })];
  });
  return { files, hasText: !document.querySelector(`[${ATTACHMENTS_ONLY_ATTRIBUTE}]`) };
}
