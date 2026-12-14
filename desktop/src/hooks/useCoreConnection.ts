import { useEffect } from 'react';

import { coreClient } from '../core/coreClient';
import type { CoreEvent, CoreStatus } from '../core/types';
import { messages, useLocaleStore } from '../i18n';
import { useChatStore } from '../stores/useChatStore';
import { useCoreStore } from '../stores/useCoreStore';
import { useRunOverviewStore } from '../stores/useRunOverviewStore';
import { useSetupStore } from '../stores/useSetupStore';
import { useToolStore } from '../stores/useToolStore';
import { announceCompletion } from '../utils/completionAlerts';
import { detectCompletion } from '../utils/completions';
import { notifyError } from '../utils/notify';

/** Liga o renderer ao núcleo: status, configuração inicial, catálogo, histórico, eventos de streaming e os avisos de fim. */
export function useCoreConnection() {
  useEffect(() => {
    const { setStatus, loadCatalog, applyProviders, reloadEffortScale, reloadAgents } = useCoreStore.getState();
    const { loadConversations, applyCoreEvent, reloadAfterCoreRestart } = useChatStore.getState();
    const { applyActivity, reset: resetToolCalls } = useToolStore.getState();
    const applyEvent = (event: CoreEvent) => {
      if (event.method === 'tool.activity') return applyActivity(event.params);
      if (event.method !== 'catalog.updated') {
        // O momento é lido antes de aplicar o evento: a execução anterior diz se ela acabou de terminar.
        const completion = detectCompletion(event, useChatStore.getState());
        applyCoreEvent(event);
        useRunOverviewStore.getState().applyCoreEvent(event);
        if (completion) announceCompletion(completion);
        return;
      }
      applyProviders(event.params);
      reloadEffortScale().catch((e) => notifyError(messages().common.errors.reloadEffort, e));
      reloadAgents().catch((e) => notifyError(messages().common.errors.reloadAgents, e));
    };
    const { load: loadSetup } = useSetupStore.getState();

    const handleStatus = (status: CoreStatus) => {
      setStatus(status);
      if (status !== 'online') return;
      // Ao (re)conectar, o núcleo pode ter reiniciado e encerrado respostas e execuções: a conversa aberta é relida.
      resetToolCalls();
      useRunOverviewStore.getState().scheduleRefresh();
      Promise.all([useLocaleStore.getState().load(), loadSetup(), loadCatalog(), loadConversations(), reloadAfterCoreRestart()]).catch(
        (e) => notifyError(messages().common.errors.loadCoreData, e),
      );
    };

    void coreClient.getStatus().then(handleStatus);
    const unsubscribeStatus = coreClient.onStatus(handleStatus);
    const unsubscribeEvents = coreClient.onEvent(applyEvent);
    // Clique num aviso do Windows: abre a conversa dele.
    const unsubscribeNotificationClicks = coreClient.onNotificationClick((conversationId) =>
      useChatStore
        .getState()
        .openConversation(conversationId)
        .catch((e) => notifyError(messages().common.errors.openConversation, e)),
    );
    return () => {
      unsubscribeStatus();
      unsubscribeEvents();
      unsubscribeNotificationClicks();
    };
  }, []);
}
