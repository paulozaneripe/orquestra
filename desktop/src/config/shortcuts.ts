import type { Messages } from '../i18n';

/** Ações com atalho de teclado. A lista é a fonte única: registra os atalhos e monta a tela que os mostra. */
export type ShortcutAction =
  | 'newConversation'
  | 'newFreeChat'
  | 'openQueue'
  | 'previousConversation'
  | 'nextConversation'
  | 'search'
  | 'find'
  | 'focusComposer'
  | 'runOverview'
  | 'toggleSidebar'
  | 'settings'
  | 'shortcuts';

export interface ShortcutDefinition {
  action: ShortcutAction;
  /** Teclas no formato do `useHotkeys` do Mantine (`mod` = Ctrl no Windows). */
  hotkeys: string[];
  /** Como aparece na tela, tecla por tecla. */
  keys: string[];
  label: (shortcuts: Messages['app']['shortcuts']) => string;
}

/** Filas com atalho: Ctrl+1 a Ctrl+9, na ordem da barra lateral. */
export const QUEUE_SHORTCUT_COUNT = 9;

export const SHORTCUTS: ShortcutDefinition[] = [
  { action: 'newConversation', hotkeys: ['mod+N'], keys: ['Ctrl', 'N'], label: (s) => s.newConversation },
  { action: 'newFreeChat', hotkeys: ['mod+shift+O'], keys: ['Ctrl', 'Shift', 'O'], label: (s) => s.newFreeChat },
  {
    action: 'openQueue',
    hotkeys: Array.from({ length: QUEUE_SHORTCUT_COUNT }, (_, index) => `mod+${index + 1}`),
    keys: ['Ctrl', '1…9'],
    label: (s) => s.openQueue,
  },
  { action: 'previousConversation', hotkeys: ['alt+ArrowUp'], keys: ['Alt', '↑'], label: (s) => s.previousConversation },
  { action: 'nextConversation', hotkeys: ['alt+ArrowDown'], keys: ['Alt', '↓'], label: (s) => s.nextConversation },
  { action: 'search', hotkeys: ['mod+K'], keys: ['Ctrl', 'K'], label: (s) => s.search },
  { action: 'find', hotkeys: ['mod+F'], keys: ['Ctrl', 'F'], label: (s) => s.find },
  { action: 'focusComposer', hotkeys: ['mod+L'], keys: ['Ctrl', 'L'], label: (s) => s.focusComposer },
  { action: 'runOverview', hotkeys: ['mod+shift+E'], keys: ['Ctrl', 'Shift', 'E'], label: (s) => s.runOverview },
  { action: 'toggleSidebar', hotkeys: ['mod+B'], keys: ['Ctrl', 'B'], label: (s) => s.toggleSidebar },
  { action: 'settings', hotkeys: ['mod+,'], keys: ['Ctrl', ','], label: (s) => s.settings },
  { action: 'shortcuts', hotkeys: ['mod+/'], keys: ['Ctrl', '/'], label: (s) => s.shortcuts },
];
