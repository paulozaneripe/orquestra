import type { UpdateStatus } from '../../electron/ipc';

export type { UpdateStatus } from '../../electron/ipc';

/** Parte da ponte do preload que cuida da atualização automática (electron/updater.ts). */
interface UpdateBridge {
  getUpdateStatus(): Promise<UpdateStatus>;
  checkForUpdates(): Promise<UpdateStatus>;
  installUpdate(): Promise<void>;
  onUpdateStatus(listener: (status: UpdateStatus) => void): () => void;
}

const bridge = window.orquestra as unknown as UpdateBridge | undefined;
const DISABLED: UpdateStatus = { state: 'disabled' };

/** Fonte única de acesso à atualização automática. Fora do Electron, fica desligada. */
export const updateClient = {
  getStatus: (): Promise<UpdateStatus> => bridge?.getUpdateStatus() ?? Promise.resolve(DISABLED),
  check: (): Promise<UpdateStatus> => bridge?.checkForUpdates() ?? Promise.resolve(DISABLED),
  install: (): Promise<void> => bridge?.installUpdate() ?? Promise.resolve(),
  onStatus: (listener: (status: UpdateStatus) => void): (() => void) => bridge?.onUpdateStatus(listener) ?? (() => undefined),
};
