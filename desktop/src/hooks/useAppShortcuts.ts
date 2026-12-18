import { useHotkeys, type HotkeyItem } from '@mantine/hooks';
import { useEffect } from 'react';

import { SHORTCUTS, type ShortcutAction } from '../config/shortcuts';
import { coreClient } from '../core/coreClient';
import type { SetupStep } from '../core/types';
import { messages } from '../i18n';
import { selectCurrentQueueId, useChatStore } from '../stores/useChatStore';
import { useCoreStore } from '../stores/useCoreStore';
import { useFindStore } from '../stores/useFindStore';
import { useSettingsStore } from '../stores/useSettingsStore';
import { useSetupStore } from '../stores/useSetupStore';
import { useShortcutHelpStore } from '../stores/useShortcutHelpStore';
import { useUiStore } from '../stores/useUiStore';
import { notifyError } from '../utils/notify';

/** Evento usado por automações (ex.: captura de telas) para trocar o tema sem interação. */
const SET_THEME_EVENT = 'orquestra:set-theme';
/** Somente no modo de captura de telas: exibe uma etapa do passo a passo ou libera o app ('skip'). */
const SETUP_PREVIEW_EVENT = 'orquestra:setup-preview';
/** Os atalhos valem também com o foco no campo de mensagem (todos usam Ctrl ou Alt). */
const NO_IGNORED_TAGS: string[] = [];

/** Quadros que o foco espera o campo de mensagem aceitar (ele é montado de novo ou sai de `inert` depois do redesenho). */
const FOCUS_ATTEMPTS = 20;

function focusComposer(attempt = 0) {
  requestAnimationFrame(() => {
    const input = document.querySelector<HTMLTextAreaElement>('[data-testid="composer-input"]');
    input?.focus();
    if (document.activeElement !== input && attempt < FOCUS_ATTEMPTS) focusComposer(attempt + 1);
  });
}

function openConversationAt(offset: 1 | -1) {
  const { conversations, activeConversationId, openConversation } = useChatStore.getState();
  if (conversations.length === 0) return;
  const current = conversations.findIndex((c) => c.id === activeConversationId);
  const target = current < 0 ? (offset === 1 ? 0 : conversations.length - 1) : current + offset;
  const conversation = conversations[target];
  if (!conversation) return;
  openConversation(conversation.id).catch((e) => notifyError(messages().common.errors.openConversation, e));
}

function startQueueAt(index: number) {
  const queue = useCoreStore.getState().queues[index];
  if (!queue) return;
  useChatStore.getState().startQueueChat(queue.id);
  focusComposer();
}

const ACTIONS: Record<Exclude<ShortcutAction, 'openQueue'>, () => void> = {
  newConversation: () => {
    const chat = useChatStore.getState();
    const queueId = selectCurrentQueueId(chat);
    if (queueId) chat.startQueueChat(queueId);
    else chat.startFreeChat();
    focusComposer();
  },
  newFreeChat: () => {
    useChatStore.getState().startFreeChat();
    focusComposer();
  },
  previousConversation: () => openConversationAt(-1),
  nextConversation: () => openConversationAt(1),
  search: () => useUiStore.getState().openSearch(),
  find: () => useFindStore.getState().open(),
  focusComposer: () => focusComposer(),
  runOverview: () => useUiStore.getState().openRunOverview(),
  toggleSidebar: () => useSettingsStore.getState().toggleSidebar(),
  settings: () => useUiStore.getState().openSettings(),
  shortcuts: () => useShortcutHelpStore.getState().toggle(),
};

/** Cada tecla da lista de atalhos com a sua ação (Ctrl+1 a Ctrl+9 abrem as filas na ordem da barra lateral). */
const HOTKEYS: HotkeyItem[] = SHORTCUTS.flatMap((shortcut) =>
  shortcut.hotkeys.map((hotkey, index): HotkeyItem => {
    const run = shortcut.action === 'openQueue' ? () => startQueueAt(index) : ACTIONS[shortcut.action];
    return [hotkey, run, { preventDefault: true }];
  }),
);

export function useAppShortcuts() {
  useHotkeys(HOTKEYS, NO_IGNORED_TAGS);

  useEffect(() => {
    const handler = (event: Event) => useSettingsStore.getState().setTheme((event as CustomEvent<string>).detail);
    window.addEventListener(SET_THEME_EVENT, handler);
    return () => window.removeEventListener(SET_THEME_EVENT, handler);
  }, []);

  useEffect(() => {
    let isMounted = true;
    const handler = (event: Event) => useSetupStore.getState().previewForCapture((event as CustomEvent<SetupStep | 'skip'>).detail);
    void coreClient.getAppInfo().then((info) => {
      if (isMounted && info?.captureMode) window.addEventListener(SETUP_PREVIEW_EVENT, handler);
    });
    return () => {
      isMounted = false;
      window.removeEventListener(SETUP_PREVIEW_EVENT, handler);
    };
  }, []);
}
