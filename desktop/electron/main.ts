import { linkAction } from './links';
import { statSync } from 'node:fs';
import path from 'node:path';

import { app, BrowserWindow, clipboard, dialog, ipcMain, Menu, nativeImage, Notification, screen, shell } from 'electron';

import { CoreProcess, type CoreNotification } from './coreProcess';
import {
  runDevCapture,
  runQueueChangesCapture,
  runQueueDeliveryCapture,
  runQueueDeniedDeliveryCapture,
  runQueueRailCapture,
  runThemeMenuCapture,
  runNotificationsCapture,
  runFailureResumeCapture,
  runPublishingApprovalCapture,
  runQueueRepositoriesCapture,
  runRecipientDetourCapture,
  runMergeRequestActionsCapture,
  runChangesRangeCapture,
  runRepositoriesCapture,
  runToolsCapture,
  runToolHistoryCapture,
  runRunOverviewCapture,
} from './devCapture';
import {
  IpcChannel,
  type AppInfo,
  type ClipboardContent,
  type CoreStatus,
  type SystemNotificationRequest,
  type TitleBarColors,
} from './ipc';
import { checkForUpdates, installUpdate, startUpdater, updateStatus } from './updater';

const DEV_SERVER_URL = process.env.VITE_DEV_SERVER_URL;
const CAPTURE_DIR = process.env.ORQUESTRA_CAPTURE_DIR;
/** Testes E2E (desktop/e2e): pasta de dados própria de cada teste. */
const E2E_DATA_DIR = process.env.ORQUESTRA_E2E_DATA_DIR;
/** Pasta de dados de teste (captura de telas ou E2E): nunca a do usuário. */
const TEST_DATA_DIR = E2E_DATA_DIR ?? (CAPTURE_DIR ? path.join(CAPTURE_DIR, 'user-data') : undefined);
const TITLE_BAR_HEIGHT = 52;
/** Os botões da janela param 1 px antes: a linha de baixo da barra de título atravessa a janela inteira. */
const WINDOW_CONTROLS_HEIGHT = TITLE_BAR_HEIGHT - 1;
/** Mesmo valor do `appId` do instalador (package.json). */
const APP_USER_MODEL_ID = 'dev.orquestra.desktop';
const CORE_BINARY = process.platform === 'win32' ? 'orquestra-core.exe' : 'orquestra-core';

/** Ícone da janela/barra de tarefas (gerado por scripts/generate-icon.py). */
function resolveAppIcon(): string {
  if (app.isPackaged) return path.join(process.resourcesPath, 'icon.ico');
  return path.join(app.getAppPath(), 'build', 'icon.ico');
}

/**
 * Idioma do Windows, para o núcleo abrir no idioma certo quando o usuário escolheu "Seguir o Windows". Os testes e as
 * capturas usam português, salvo se `ORQUESTRA_SYSTEM_LOCALE` vier definido (teste do inglês).
 */
function systemLocale(): string {
  if (TEST_DATA_DIR) return 'pt-BR';
  return app.getPreferredSystemLanguages()[0] ?? app.getLocale();
}

function resolveCoreBinary(): string {
  if (app.isPackaged) return path.join(process.resourcesPath, 'core', CORE_BINARY);
  return path.join(app.getAppPath(), 'resources', 'core', CORE_BINARY);
}

// A captura de telas e os testes E2E usam dados próprios para não alterar as preferências reais (tema, sidebar etc.) e
// ligam o provedor de demonstração (Eco) no núcleo, que só existe para testes. A trava de instância única é por pasta de
// dados: um teste roda com o app do usuário aberto.
if (TEST_DATA_DIR) {
  app.setPath('userData', TEST_DATA_DIR);
  process.env.ORQUESTRA_DEMO_PROVIDER = '1';
}

// O núcleo grava a configuração (sem segredos) na mesma pasta de dados do app.
const core = new CoreProcess(resolveCoreBinary(), ['--data-dir', app.getPath('userData')]);
let mainWindow: BrowserWindow | null = null;

function broadcast(channel: string, payload: unknown): void {
  mainWindow?.webContents.send(channel, payload);
}

function isExternalUrl(url: string): boolean {
  return /^https?:\/\//i.test(url) && !(DEV_SERVER_URL && url.startsWith(DEV_SERVER_URL));
}

/** Tamanho com que a janela abre numa tela grande; menor que isso, a janela ocupa parte da área útil da tela. */
const PREFERRED_WINDOW_SIZE = { width: 1440, height: 900 };
const MIN_WINDOW_SIZE = { width: 900, height: 600 };
/** Fração da área útil (sem a barra de tarefas) que a janela ocupa no máximo, para sobrar uma borda em notebooks. */
const MAX_WORK_AREA_FRACTION = 0.94;
/** Tamanho dos testes E2E: fixo, para o layout não depender da tela da máquina que roda. */
const E2E_WINDOW_SIZE = { width: 1360, height: 860 };

/** Tamanho inicial da janela: o preferido, sem passar da área útil da tela principal (nem ficar abaixo do mínimo). */
function initialWindowSize(): { width: number; height: number } {
  if (process.env.ORQUESTRA_E2E_DATA_DIR) return E2E_WINDOW_SIZE;
  const workArea = screen.getPrimaryDisplay().workAreaSize;
  const fit = (preferred: number, available: number, minimum: number) =>
    Math.max(minimum, Math.min(preferred, Math.floor(available * MAX_WORK_AREA_FRACTION)));
  return {
    width: fit(PREFERRED_WINDOW_SIZE.width, workArea.width, MIN_WINDOW_SIZE.width),
    height: fit(PREFERRED_WINDOW_SIZE.height, workArea.height, MIN_WINDOW_SIZE.height),
  };
}

function createWindow(): void {
  mainWindow = new BrowserWindow({
    ...initialWindowSize(),
    minWidth: MIN_WINDOW_SIZE.width,
    minHeight: MIN_WINDOW_SIZE.height,
    show: false,
    backgroundColor: '#212121',
    title: 'Orquestra',
    icon: resolveAppIcon(),
    titleBarStyle: 'hidden',
    titleBarOverlay: { color: '#00000000', symbolColor: '#ececec', height: WINDOW_CONTROLS_HEIGHT },
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      spellcheck: false,
    },
  });

  // Links externos abrem no navegador do sistema; o app nunca navega para fora.
  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    if (isExternalUrl(url)) void shell.openExternal(url);
    return { action: 'deny' };
  });
  mainWindow.webContents.on('will-navigate', (event, url) => {
    // Recarregar a própria página é permitido (a troca de idioma recarrega a tela).
    if (url === mainWindow?.webContents.getURL()) return;
    event.preventDefault();
    if (isExternalUrl(url)) void shell.openExternal(url);
  });

  // Mostra quando a página carrega: com a janela escondida, o Windows só pinta o primeiro quadro (e emite ready-to-show)
  // uns 4 s depois. O fundo já tem a cor do tema, então não pisca branco.
  const showWindow = () => {
    if (mainWindow && !mainWindow.isVisible()) mainWindow.show();
  };
  mainWindow.webContents.once('did-finish-load', showWindow);
  mainWindow.once('ready-to-show', showWindow);
  mainWindow.on('closed', () => (mainWindow = null));

  if (DEV_SERVER_URL) void mainWindow.loadURL(DEV_SERVER_URL);
  else void mainWindow.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));

  if (CAPTURE_DIR) {
    const scenarios: Record<string, typeof runDevCapture> = {
      ferramentas: runToolsCapture,
      repositorios: runRepositoriesCapture,
      'fila-repositorios': runQueueRepositoriesCapture,
      'fila-entrega': runQueueDeliveryCapture,
      'fila-alteracoes': runQueueChangesCapture,
      'fila-entrega-negada': runQueueDeniedDeliveryCapture,
      'fila-coluna': runQueueRailCapture,
      tema: runThemeMenuCapture,
      publicacao: runPublishingApprovalCapture,
      notificacoes: runNotificationsCapture,
      'falha-continuar': runFailureResumeCapture,
      'fila-volta': runRecipientDetourCapture,
      'aba-mrs': runMergeRequestActionsCapture,
      'alteracoes-commits': runChangesRangeCapture,
      'historico-ferramentas': runToolHistoryCapture,
      'acompanhar-execucoes': runRunOverviewCapture,
    };
    const runCapture = scenarios[process.env.ORQUESTRA_CAPTURE_SCENARIO ?? ''] ?? runDevCapture;
    mainWindow.webContents.once('did-finish-load', () => void runCapture(mainWindow!, CAPTURE_DIR));
  }
}

function registerIpc(): void {
  ipcMain.handle(IpcChannel.LinkAction, (event, action, url) => {
    if (!mainWindow || event.sender !== mainWindow.webContents || event.senderFrame !== mainWindow.webContents.mainFrame)
      throw new Error('Invalid sender');
    return linkAction(mainWindow, action, url);
  });
  ipcMain.handle(IpcChannel.CoreInvoke, (_, method: string, params?: unknown) => core.request(method, params));
  ipcMain.handle(IpcChannel.CoreGetStatus, () => core.status);
  ipcMain.handle(IpcChannel.AppInfo, (): AppInfo => ({
    appVersion: app.getVersion(),
    electronVersion: process.versions.electron,
    chromeVersion: process.versions.chrome,
    platform: process.platform,
    captureMode: Boolean(TEST_DATA_DIR),
  }));
  ipcMain.handle(IpcChannel.PickFolder, async (event, title: string): Promise<string | null> => {
    const window = BrowserWindow.fromWebContents(event.sender);
    const options = { title, properties: ['openDirectory' as const] };
    const result = window ? await dialog.showOpenDialog(window, options) : await dialog.showOpenDialog(options);
    return result.canceled ? null : (result.filePaths[0] ?? null);
  });
  // Só pastas que existem: o renderer não abre arquivos nem programas por aqui.
  ipcMain.handle(IpcChannel.OpenFolder, async (_, folder: string) => {
    if (typeof folder !== 'string' || !path.isAbsolute(folder) || !statSync(folder, { throwIfNoEntry: false })?.isDirectory()) return;
    await shell.openPath(folder);
  });
  // Copia para a área de transferência a imagem que está nesse ponto da página (menu do botão direito sobre uma imagem).
  ipcMain.handle(IpcChannel.CopyImageAt, (event, x: unknown, y: unknown) => {
    if (typeof x !== 'number' || typeof y !== 'number' || !Number.isFinite(x) || !Number.isFinite(y)) return;
    event.sender.copyImageAt(Math.round(x), Math.round(y));
  });
  ipcMain.handle(IpcChannel.WriteClipboard, (_, content: ClipboardContent) => {
    if (typeof content?.text !== 'string' || typeof content.html !== 'string') return;
    const image = typeof content.imageDataUrl === 'string' ? nativeImage.createFromDataURL(content.imageDataUrl) : undefined;
    clipboard.write({ text: content.text, html: content.html, image: image && !image.isEmpty() ? image : undefined });
  });
  ipcMain.on(IpcChannel.ShowNotification, (event, request: SystemNotificationRequest) => showSystemNotification(event.sender, request));
  ipcMain.on(IpcChannel.SetTitleBarColors, (event, colors: TitleBarColors) => {
    const window = BrowserWindow.fromWebContents(event.sender);
    if (process.platform !== 'darwin') window?.setTitleBarOverlay({ ...colors, height: WINDOW_CONTROLS_HEIGHT });
    window?.setBackgroundColor(colors.color);
  });

  ipcMain.handle(IpcChannel.UpdateGetStatus, () => updateStatus());
  ipcMain.handle(IpcChannel.UpdateCheck, () => checkForUpdates());
  ipcMain.handle(IpcChannel.UpdateInstall, () => installUpdate());

  core.on('notification', (notification: CoreNotification) => broadcast(IpcChannel.CoreEvent, notification));
  core.on('status', (status: CoreStatus) => broadcast(IpcChannel.CoreStatus, status));
}

/** Notificações ainda na tela: sem a referência, o coletor de lixo some com o aviso e o clique deixa de chegar. */
const visibleNotifications = new Set<Notification>();

/**
 * Aviso do Windows só com a janela fora de foco (minimizada ou atrás de outra): com o app à frente, o som basta. Sem som
 * próprio: o do Orquestra já tocou. O clique traz a janela e abre a conversa.
 */
function showSystemNotification(sender: Electron.WebContents, request: SystemNotificationRequest): void {
  const window = BrowserWindow.fromWebContents(sender);
  if (!window || window.isFocused() || !Notification.isSupported()) return;
  const notification = new Notification({ title: request.title, body: request.body, icon: resolveAppIcon(), silent: true });
  const forget = () => visibleNotifications.delete(notification);
  notification.on('click', () => {
    forget();
    if (window.isDestroyed()) return;
    if (window.isMinimized()) window.restore();
    window.show();
    window.focus();
    window.webContents.send(IpcChannel.NotificationClicked, request.conversationId);
  });
  notification.on('close', forget);
  notification.on('failed', (_, error) => {
    forget();
    console.error(`[notificação] o Windows recusou o aviso: ${error}`);
  });
  visibleNotifications.add(notification);
  notification.show();
}

function bootstrap(): void {
  app.on('second-instance', () => {
    if (!mainWindow) return;
    if (mainWindow.isMinimized()) mainWindow.restore();
    mainWindow.focus();
  });

  // Identidade do app nos avisos do Windows (a mesma do appId do instalador).
  if (process.platform === 'win32') app.setAppUserModelId(APP_USER_MODEL_ID);

  app.whenReady().then(() => {
    Menu.setApplicationMenu(null);
    registerIpc();
    process.env.ORQUESTRA_SYSTEM_LOCALE ??= systemLocale();
    core.start();
    createWindow();
    startUpdater(Boolean(TEST_DATA_DIR), (status) => broadcast(IpcChannel.UpdateStatus, status));
  });

  app.on('window-all-closed', () => {
    core.stop();
    app.quit();
  });
}

// Uma única instância: a segunda apenas foca a janela existente.
if (app.requestSingleInstanceLock()) bootstrap();
else app.quit();
