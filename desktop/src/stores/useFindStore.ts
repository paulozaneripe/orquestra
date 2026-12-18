import { create } from 'zustand';

/** Localizar na página (Ctrl+F). */
interface FindState {
  isOpen: boolean;
  /** Muda a cada Ctrl+F: com a barra já aberta, o campo volta ao foco com o texto selecionado. */
  focusRequest: number;
  open: () => void;
  close: () => void;
}

export const useFindStore = create<FindState>((set) => ({
  isOpen: false,
  focusRequest: 0,
  open: () => set((s) => ({ isOpen: true, focusRequest: s.focusRequest + 1 })),
  close: () => set({ isOpen: false }),
}));
