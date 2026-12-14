// Atualização automática pelas Releases do GitHub (electron-updater). Só no app instalado pelo instalador: a pasta
// win-unpacked e o modo de teste não se atualizam. A versão nova baixa sozinha e entra ao reiniciar (ou ao fechar o app).
import { existsSync } from 'node:fs';
import path from 'node:path';

import { app } from 'electron';
import { autoUpdater } from 'electron-updater';

import type { UpdateProblem, UpdateStatus } from './ipc';

/** Procura versão nova ao abrir (depois de a janela estar de pé) e a cada 4 horas. */
const FIRST_CHECK_DELAY_MS = 15_000;
const CHECK_INTERVAL_MS = 4 * 60 * 60 * 1000;
/** Desinstalador que o instalador (NSIS) deixa ao lado do executável: marca o app instalado. */
const UNINSTALLER = 'Uninstall Orquestra.exe';
/** Só para testar a atualização: um servidor local com o latest.yml e o instalador (provedor genérico). */
const FEED_OVERRIDE = process.env.ORQUESTRA_UPDATE_FEED_URL;

/** Códigos do electron-updater (e do HTTP) de quando não há versão publicada para ler. */
const NO_RELEASE_CODES = new Set([
  'HTTP_ERROR_404',
  'ERR_UPDATER_LATEST_VERSION_NOT_FOUND',
  'ERR_UPDATER_NO_PUBLISHED_VERSIONS',
  'ERR_UPDATER_CHANNEL_FILE_NOT_FOUND',
  'ERR_UPDATER_ASSET_NOT_FOUND',
]);
/** Erros de rede do Node; os do Chromium vêm na mensagem como `net::ERR_...`. */
const OFFLINE_CODES = new Set(['ENOTFOUND', 'EAI_AGAIN', 'ECONNREFUSED', 'ECONNRESET', 'ETIMEDOUT', 'ENETUNREACH']);

let status: UpdateStatus = { state: 'disabled' };
let notify: (status: UpdateStatus) => void = () => {};

function setStatus(next: UpdateStatus): void {
  status = next;
  notify(status);
}

function problemOf(error: unknown): UpdateProblem {
  const code = (error as { code?: unknown } | null)?.code;
  const message = error instanceof Error ? error.message : String(error);
  if (typeof code === 'string' && NO_RELEASE_CODES.has(code)) return 'noRelease';
  if ((typeof code === 'string' && OFFLINE_CODES.has(code)) || message.includes('net::ERR_')) return 'offline';
  return 'failed';
}

/** Guarda a falha para a tela; a mensagem completa (com a resposta do GitHub) fica só no log. */
function failWith(error: unknown): void {
  console.error(`[atualização] ${error instanceof Error ? error.message : String(error)}`);
  // Uma falha não apaga uma versão já baixada: ela ainda entra ao reiniciar.
  if (status.state !== 'downloaded') setStatus({ state: 'error', problem: problemOf(error) });
}

function isInstalledApp(): boolean {
  return app.isPackaged && existsSync(path.join(path.dirname(process.execPath), UNINSTALLER));
}

export function updateStatus(): UpdateStatus {
  return status;
}

/** Liga o atualizador; `onStatus` recebe cada mudança (para a tela). Em teste (`isTestRun`) fica desligado. */
export function startUpdater(isTestRun: boolean, onStatus: (status: UpdateStatus) => void): void {
  notify = onStatus;
  if (!FEED_OVERRIDE && (isTestRun || !isInstalledApp())) return;

  if (FEED_OVERRIDE) {
    autoUpdater.forceDevUpdateConfig = true;
    autoUpdater.setFeedURL({ provider: 'generic', url: FEED_OVERRIDE });
  }
  autoUpdater.autoDownload = true;
  autoUpdater.autoInstallOnAppQuit = true;
  autoUpdater.logger = null;

  let version = '';
  autoUpdater.on('checking-for-update', () => setStatus({ state: 'checking' }));
  autoUpdater.on('update-not-available', () => setStatus({ state: 'upToDate', checkedAt: Date.now() }));
  autoUpdater.on('update-available', (info) => {
    version = info.version;
    setStatus({ state: 'downloading', version, percent: 0 });
  });
  autoUpdater.on('download-progress', (progress) => setStatus({ state: 'downloading', version, percent: Math.round(progress.percent) }));
  autoUpdater.on('update-downloaded', (info) => setStatus({ state: 'downloaded', version: info.version }));
  autoUpdater.on('error', failWith);

  setStatus({ state: 'idle' });
  setTimeout(() => void checkForUpdates(), FIRST_CHECK_DELAY_MS);
  setInterval(() => void checkForUpdates(), CHECK_INTERVAL_MS);
}

/** Procura agora (botão "Procurar atualizações"). Com o atualizador desligado, não faz nada. */
export async function checkForUpdates(): Promise<UpdateStatus> {
  if (status.state === 'disabled' || status.state === 'downloaded' || status.state === 'downloading') return status;
  try {
    await autoUpdater.checkForUpdates();
  } catch (error) {
    failWith(error);
  }
  return status;
}

/** Fecha o app e roda o instalador da versão baixada em silêncio; o app abre de novo já atualizado. */
export function installUpdate(): void {
  if (status.state !== 'downloaded') return;
  autoUpdater.quitAndInstall(true, true);
}
