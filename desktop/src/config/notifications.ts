/** Momentos que podem avisar o usuário. Chaves gravadas nas preferências: não renomear. */
export type CompletionKind = 'agentSucceeded' | 'agentFailed' | 'runSucceeded' | 'freeChatReplied';

/** Sons do app (sintetizados, sem arquivo). Chaves gravadas nas preferências: não renomear. */
export type NotificationSoundId = 'none' | 'bolha' | 'cristal' | 'gota' | 'madeira' | 'sino';

export interface CompletionPreference {
  sound: NotificationSoundId;
  /** Aviso do Windows quando o Orquestra não está em primeiro plano. */
  showsSystemNotification: boolean;
}

export type CompletionPreferences = Record<CompletionKind, CompletionPreference>;

/** Ordem da seção Notificações (título e descrição de cada momento em `settings.notifications.kinds`). */
export const COMPLETION_KINDS: CompletionKind[] = ['agentSucceeded', 'agentFailed', 'runSucceeded', 'freeChatReplied'];

/** "Nenhum" primeiro, depois os sons em ordem alfabética (nomes em `settings.notifications.sounds`). */
export const NOTIFICATION_SOUND_IDS: NotificationSoundId[] = ['none', 'bolha', 'cristal', 'gota', 'madeira', 'sino'];

export const DEFAULT_COMPLETION_PREFERENCES: CompletionPreferences = {
  agentSucceeded: { sound: 'none', showsSystemNotification: false },
  agentFailed: { sound: 'madeira', showsSystemNotification: true },
  runSucceeded: { sound: 'cristal', showsSystemNotification: true },
  freeChatReplied: { sound: 'bolha', showsSystemNotification: false },
};
