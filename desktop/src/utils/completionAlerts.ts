import { coreClient } from '../core/coreClient';
import { messages } from '../i18n';
import { useChatStore } from '../stores/useChatStore';
import { useCoreStore } from '../stores/useCoreStore';
import { useNotificationStore } from '../stores/useNotificationStore';
import type { Completion } from './completions';
import { playNotificationSound } from './sounds';
import { truncate } from './text';

/** Num painel de juízes, a falha de um cancela os outros e pode vir junto de outras: um aviso por conversa nesse intervalo. */
const REPEATED_FAILURE_WINDOW_MS = 3000;
const ERROR_PREVIEW_LENGTH = 140;

const lastFailureAt = new Map<string, number>();

/** Toca o som e mostra o aviso do Windows do momento, conforme as preferências de Notificações. */
export function announceCompletion(completion: Completion): void {
  if (completion.kind === 'agentFailed') {
    const now = Date.now();
    const previous = lastFailureAt.get(completion.conversationId);
    lastFailureAt.set(completion.conversationId, now);
    if (previous !== undefined && now - previous < REPEATED_FAILURE_WINDOW_MS) return;
  }
  alert(completion);
}

function alert(completion: Completion): void {
  const preference = useNotificationStore.getState().preferences[completion.kind];
  playNotificationSound(preference.sound);
  if (preference.showsSystemNotification)
    coreClient.showNotification({ ...describe(completion), conversationId: completion.conversationId });
}

/** Título e texto do aviso do Windows. */
function describe(completion: Completion): { title: string; body: string } {
  const t = messages().settings.notifications.alerts;
  const conversationTitle =
    useChatStore.getState().conversations.find((c) => c.id === completion.conversationId)?.title || t.untitledConversation;
  const agentName = useCoreStore.getState().agents.find((a) => a.id === completion.agentId)?.name ?? t.unknownAgent;
  switch (completion.kind) {
    case 'agentSucceeded':
      return { title: t.agentSucceeded(agentName), body: conversationTitle };
    case 'agentFailed':
      return {
        title: t.agentFailed(agentName),
        body: completion.errorMessage
          ? `${conversationTitle}: ${truncate(completion.errorMessage, ERROR_PREVIEW_LENGTH)}`
          : conversationTitle,
      };
    case 'runSucceeded':
      return { title: t.runSucceeded, body: conversationTitle };
    case 'freeChatReplied':
      return { title: t.freeChatReplied, body: conversationTitle };
  }
}
