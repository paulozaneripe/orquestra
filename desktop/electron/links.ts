import { type BrowserWindow, clipboard } from 'electron';

function web(value: string) {
  try {
    const url = new URL(value);
    return ['https:', 'http:'].includes(url.protocol) && !url.username && !url.password ? url : null;
  } catch {
    return null;
  }
}

export async function linkAction(parent: BrowserWindow, action: unknown, value: unknown) {
  const url = typeof value === 'string' ? web(value) : null;
  if (!url) throw new Error('Invalid web URL');
  switch (action) {
    case 'copy':
      return clipboard.writeText(url.href);
    case 'save':
      // O Electron solicita o destino e baixa o recurso apenas a pedido do usuário.
      return parent.webContents.downloadURL(url.href);
    default:
      throw new Error('Invalid link action');
  }
}
