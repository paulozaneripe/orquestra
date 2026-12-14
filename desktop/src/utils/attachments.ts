import { coreClient } from '../core/coreClient';
import type { AttachmentInfo, AttachmentKind, AttachmentLimits } from '../core/types';
import { intlLocale, messages } from '../i18n';

let limitsRequest: Promise<AttachmentLimits> | null = null;

/** Limites do núcleo, pedidos uma vez por sessão (em falha, pede de novo na próxima vez). */
export function loadAttachmentLimits(): Promise<AttachmentLimits> {
  limitsRequest ??= coreClient.attachmentLimits().catch((error) => {
    limitsRequest = null;
    throw error;
  });
  return limitsRequest;
}

/** Conteúdo do arquivo em base64, como o núcleo recebe (o arquivo não passa por caminho no disco). */
export function readFileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = String(reader.result);
      resolve(dataUrl.slice(dataUrl.indexOf(',') + 1));
    };
    reader.onerror = () => reject(new Error(messages().chat.attachments.readFailed(file.name)));
    reader.readAsDataURL(file);
  });
}

/** Palpite antes do envio, só para o ícone; quem decide o tipo é o núcleo, pelo conteúdo. */
export function guessAttachmentKind(file: File): AttachmentKind {
  if (file.type.startsWith('image/')) return 'image';
  if (file.type === 'application/pdf') return 'pdf';
  return 'text';
}

/** Mesmo formato do núcleo: "2 KB", "5,0 MB" (o separador decimal segue o idioma). */
export function formatFileSize(bytes: number): string {
  const megabyte = 1024 * 1024;
  if (bytes < megabyte) return `${Math.max(1, Math.ceil(bytes / 1024))} KB`;
  const megabytes = new Intl.NumberFormat(intlLocale(), { minimumFractionDigits: 1, maximumFractionDigits: 1, useGrouping: false });
  return `${megabytes.format(bytes / megabyte)} MB`;
}

/** Endereço local (blob:) de cada anexo já enviado; criado uma vez por sessão e reaproveitado em toda a conversa. */
const objectUrls = new Map<string, Promise<string>>();

export function attachmentObjectUrl(attachment: AttachmentInfo): Promise<string> {
  let url = objectUrls.get(attachment.id);
  if (!url) {
    url = coreClient.getAttachment(attachment.id).then(({ dataBase64, mediaType }) => {
      const bytes = Uint8Array.from(atob(dataBase64), (c) => c.charCodeAt(0));
      return URL.createObjectURL(new Blob([bytes], { type: mediaType }));
    });
    url.catch(() => objectUrls.delete(attachment.id));
    objectUrls.set(attachment.id, url);
  }
  return url;
}

/** A prévia do compositor passa a valer para a mensagem enviada: a imagem não volta do núcleo. */
export function rememberAttachmentObjectUrl(attachmentId: string, url: string) {
  objectUrls.set(attachmentId, Promise.resolve(url));
}
