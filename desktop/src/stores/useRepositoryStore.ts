import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { RepositoryOverview } from '../core/types';

interface RepositoryState {
  /** Pastas raiz e repositórios achados (o núcleo é a fonte da verdade); null até a primeira leitura. */
  overview: RepositoryOverview | null;
  /** Uma varredura em andamento (pode levar alguns segundos em pastas grandes). */
  isScanning: boolean;
  load: () => Promise<void>;
  rescan: () => Promise<void>;
  addRoot: (path: string) => Promise<void>;
  removeRoot: (path: string) => Promise<void>;
}

export const useRepositoryStore = create<RepositoryState>()((set, get) => {
  const scanning = async (scan: () => Promise<RepositoryOverview>) => {
    set({ isScanning: true });
    try {
      set({ overview: await scan() });
    } finally {
      set({ isScanning: false });
    }
  };
  const roots = () => get().overview?.roots.map((root) => root.path) ?? [];

  return {
    overview: null,
    isScanning: false,
    load: () => scanning(coreClient.repositoryOverview),
    rescan: () => scanning(coreClient.rescanRepositories),
    addRoot: (path) => scanning(() => coreClient.setRepositoryRoots([...roots(), path])),
    removeRoot: (path) => scanning(() => coreClient.setRepositoryRoots(roots().filter((root) => root !== path))),
  };
});
