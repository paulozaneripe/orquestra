import { create } from 'zustand';

/** Janela que lista os atalhos de teclado (Ctrl+/). */
interface ShortcutHelpState {
  isOpen: boolean;
  open: () => void;
  close: () => void;
  toggle: () => void;
}

export const useShortcutHelpStore = create<ShortcutHelpState>((set) => ({
  isOpen: false,
  open: () => set({ isOpen: true }),
  close: () => set({ isOpen: false }),
  toggle: () => set((s) => ({ isOpen: !s.isOpen })),
}));
