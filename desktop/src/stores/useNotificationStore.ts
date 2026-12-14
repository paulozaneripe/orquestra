import { create } from 'zustand';
import { persist } from 'zustand/middleware';

import {
  DEFAULT_COMPLETION_PREFERENCES,
  type CompletionKind,
  type CompletionPreference,
  type CompletionPreferences,
} from '../config/notifications';

const STORAGE_KEY = 'orquestra.notifications';

interface NotificationState {
  preferences: CompletionPreferences;
  updatePreference: (kind: CompletionKind, change: Partial<CompletionPreference>) => void;
}

/** Som e aviso do Windows de cada momento (Configurações > Notificações), gravados neste computador. */
export const useNotificationStore = create<NotificationState>()(
  persist(
    (set) => ({
      preferences: DEFAULT_COMPLETION_PREFERENCES,
      updatePreference: (kind, change) =>
        set((s) => ({ preferences: { ...s.preferences, [kind]: { ...s.preferences[kind], ...change } } })),
    }),
    {
      name: STORAGE_KEY,
      partialize: ({ preferences }) => ({ preferences }),
      // Momentos novos ganham o padrão; os gravados continuam como o usuário deixou.
      merge: (persisted, current) => {
        const saved = (persisted as Partial<NotificationState> | undefined)?.preferences ?? {};
        return { ...current, preferences: { ...DEFAULT_COMPLETION_PREFERENCES, ...saved } };
      },
    },
  ),
);
