import { toBlob } from 'html-to-image';

/** Marca, num elemento capturado, o que fica de fora da imagem (botões da tela). */
export const CAPTURE_HIDDEN_ATTRIBUTE = 'data-capture-hidden';

/**
 * O elemento como ele aparece na tela, numa imagem PNG em dobro da resolução (legível ao ampliar), com o fundo dele e sem
 * os botões marcados com `CAPTURE_HIDDEN_ATTRIBUTE`.
 */
export async function elementToPngFile(element: HTMLElement, fileName: string): Promise<File> {
  const blob = await toBlob(element, {
    pixelRatio: 2,
    backgroundColor: getComputedStyle(element).backgroundColor,
    filter: (node) => !(node instanceof HTMLElement && node.hasAttribute(CAPTURE_HIDDEN_ATTRIBUTE)),
  });
  if (!blob) throw new Error('Imagem vazia');
  return new File([blob], fileName, { type: 'image/png' });
}
