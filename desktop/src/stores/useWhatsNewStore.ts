import { create } from 'zustand';

import type { ChangelogEntry } from '../config/changelog';

interface WhatsNewState {
  /** Versões mostradas na janela de novidades; `null` com ela fechada. */
  entries: ChangelogEntry[] | null;
  /** O que a janela mostra: as versões novas (depois de atualizar) ou todo o histórico (pelas Configurações). */
  mode: 'update' | 'history';
  open: (entries: ChangelogEntry[], mode: WhatsNewState['mode']) => void;
  close: () => void;
}

export const useWhatsNewStore = create<WhatsNewState>()((set) => ({
  entries: null,
  mode: 'update',
  open: (entries, mode) => set({ entries, mode }),
  close: () => set({ entries: null }),
}));
