/** Baixa um conteúdo gerado no app; o Electron abre a janela de salvar. */
export function downloadBlob(fileName: string, blob: Blob): void {
  const url = URL.createObjectURL(blob);
  downloadUrl(fileName, url);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function downloadUrl(fileName: string, url: string): void {
  const link = document.createElement('a');
  link.href = url;
  link.download = fileName;
  link.click();
}

export const svgBlob = (svg: string) => new Blob([svg], { type: 'image/svg+xml' });
