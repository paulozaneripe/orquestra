import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron';

import {
  IpcChannel,
  type AppInfo,
  type ClipboardContent,
  type CoreStatus,
  type SystemNotificationRequest,
  type TitleBarColors,
  type UpdateStatus,
} from './ipc';
import type { CoreNotification } from './coreProcess';

/** API mínima exposta ao renderer. Nenhum acesso a Node, fs ou processos. */
const api = {
  invoke: (method: string, params?: unknown): Promise<unknown> => ipcRenderer.invoke(IpcChannel.CoreInvoke, method, params),

  onEvent: (listener: (event: CoreNotification) => void): (() => void) => {
    const handler = (_: IpcRendererEvent, event: CoreNotification) => listener(event);
    ipcRenderer.on(IpcChannel.CoreEvent, handler);
    return () => ipcRenderer.removeListener(IpcChannel.CoreEvent, handler);
  },

  getStatus: (): Promise<CoreStatus> => ipcRenderer.invoke(IpcChannel.CoreGetStatus),

  onStatus: (listener: (status: CoreStatus) => void): (() => void) => {
    const handler = (_: IpcRendererEvent, status: CoreStatus) => listener(status);
    ipcRenderer.on(IpcChannel.CoreStatus, handler);
    return () => ipcRenderer.removeListener(IpcChannel.CoreStatus, handler);
  },

  getAppInfo: (): Promise<AppInfo> => ipcRenderer.invoke(IpcChannel.AppInfo),

  setTitleBarColors: (colors: TitleBarColors): void => ipcRenderer.send(IpcChannel.SetTitleBarColors, colors),

  /** Seletor de pasta do sistema; `null` quando o usuário cancela. */
  pickFolder: (title: string): Promise<string | null> => ipcRenderer.invoke(IpcChannel.PickFolder, title),

  /** Abre uma pasta existente no gerenciador de arquivos. */
  openFolder: (path: string): Promise<void> => ipcRenderer.invoke(IpcChannel.OpenFolder, path),

  /** Copia a imagem que está nesse ponto da página (coordenadas da janela). */
  linkAction: (action: 'save' | 'copy', url: string): Promise<void> => ipcRenderer.invoke(IpcChannel.LinkAction, action, url),
  copyImageAt: (x: number, y: number): Promise<void> => ipcRenderer.invoke(IpcChannel.CopyImageAt, x, y),

  /** Texto, HTML e uma imagem na área de transferência, de uma vez (o colar escolhe o formato). */
  writeClipboard: (content: ClipboardContent): Promise<void> => ipcRenderer.invoke(IpcChannel.WriteClipboard, content),

  /** Aviso do Windows; o processo principal só mostra com a janela fora de foco. */
  showNotification: (request: SystemNotificationRequest): void => ipcRenderer.send(IpcChannel.ShowNotification, request),

  /** Atualização automática: situação, procurar agora e reiniciar com a versão baixada. */
  getUpdateStatus: (): Promise<UpdateStatus> => ipcRenderer.invoke(IpcChannel.UpdateGetStatus),
  checkForUpdates: (): Promise<UpdateStatus> => ipcRenderer.invoke(IpcChannel.UpdateCheck),
  installUpdate: (): Promise<void> => ipcRenderer.invoke(IpcChannel.UpdateInstall),
  onUpdateStatus: (listener: (status: UpdateStatus) => void): (() => void) => {
    const handler = (_: IpcRendererEvent, status: UpdateStatus) => listener(status);
    ipcRenderer.on(IpcChannel.UpdateStatus, handler);
    return () => ipcRenderer.removeListener(IpcChannel.UpdateStatus, handler);
  },

  /** Clique num aviso: a conversa dele. */
  onNotificationClick: (listener: (conversationId: string) => void): (() => void) => {
    const handler = (_: IpcRendererEvent, conversationId: string) => listener(conversationId);
    ipcRenderer.on(IpcChannel.NotificationClicked, handler);
    return () => ipcRenderer.removeListener(IpcChannel.NotificationClicked, handler);
  },
};

export type OrquestraBridge = typeof api;

contextBridge.exposeInMainWorld('orquestra', api);
