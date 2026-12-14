import { create } from 'zustand';

import { updateClient, type UpdateStatus } from '../core/updateClient';

interface UpdateState {
  status: UpdateStatus;
  /** Lê a situação e passa a acompanhar as mudanças; devolve a função que para de acompanhar. */
  watch: () => () => void;
  check: () => Promise<void>;
  install: () => Promise<void>;
}

export const useUpdateStore = create<UpdateState>((set) => ({
  status: { state: 'disabled' },

  watch: () => {
    void updateClient.getStatus().then((status) => set({ status }));
    return updateClient.onStatus((status) => set({ status }));
  },

  check: async () => set({ status: await updateClient.check() }),

  install: () => updateClient.install(),
}));
