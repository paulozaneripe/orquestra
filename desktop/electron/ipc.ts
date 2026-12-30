/** Canais IPC entre main e preload. Fonte única: não duplicar strings em outros arquivos. */
export const IpcChannel = {
  LinkAction: 'link:action',
  CoreInvoke: 'core:invoke',
  CoreEvent: 'core:event',
  CoreStatus: 'core:status',
  CoreGetStatus: 'core:get-status',
  AppInfo: 'app:info',
  SetTitleBarColors: 'window:set-title-bar-colors',
  PickFolder: 'dialog:pick-folder',
  OpenFolder: 'shell:open-folder',
  CopyImageAt: 'clipboard:copy-image-at',
  WriteClipboard: 'clipboard:write',
  ShowNotification: 'notification:show',
  NotificationClicked: 'notification:clicked',
  UpdateGetStatus: 'update:get-status',
  UpdateCheck: 'update:check',
  UpdateInstall: 'update:install',
  UpdateStatus: 'update:status',
} as const;

/**
 * Situação da atualização automática. `disabled`: fora do app instalado (pasta win-unpacked, desenvolvimento, testes).
 * `downloaded`: a versão nova entra ao reiniciar ou ao fechar o app.
 */
export type UpdateStatus =
  | { state: 'disabled' }
  | { state: 'idle' }
  | { state: 'checking' }
  | { state: 'upToDate'; checkedAt: number }
  | { state: 'downloading'; version: string; percent: number }
  | { state: 'downloaded'; version: string }
  | { state: 'error'; problem: UpdateProblem };

/**
 * Por que a procura falhou, para a tela dizer em poucas palavras (o detalhe vai para o log). `noRelease`: o GitHub não
 * tem versão publicada (ou o repositório não é público). `offline`: sem conexão. `failed`: qualquer outra falha.
 */
export type UpdateProblem = 'noRelease' | 'offline' | 'failed';

/** O que vai para a área de transferência de uma vez: texto, HTML e, opcionalmente, uma imagem (data URL PNG ou JPEG). */
export interface ClipboardContent {
  text: string;
  html: string;
  imageDataUrl?: string;
}

export type CoreStatus = 'connecting' | 'online' | 'offline';

export interface TitleBarColors {
  color: string;
  symbolColor: string;
}

/** Aviso do Windows pedido pelo renderer; o clique devolve a conversa. */
export interface SystemNotificationRequest {
  title: string;
  body: string;
  conversationId: string;
}

export interface AppInfo {
  appVersion: string;
  electronVersion: string;
  chromeVersion: string;
  platform: NodeJS.Platform;
  /** Captura de telas ou testes E2E: libera a pré-visualização das telas sem configuração real. */
  captureMode: boolean;
}
