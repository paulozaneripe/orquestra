import { Group } from '@mantine/core';

import { useCurrentQueue } from '../../hooks/useCurrentQueue';
import { useChatStore } from '../../stores/useChatStore';
import { findProvider, useCoreStore } from '../../stores/useCoreStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { ContextRing } from '../molecules/ContextRing';
import { ModelSelector } from '../molecules/ModelSelector';
import { PermissionModeMenu } from '../molecules/PermissionModeMenu';
import { QueueModelsSummary } from '../molecules/QueueModelsSummary';

/**
 * Barra abaixo do compositor. O modo de permissão vale em qualquer chat. No chat livre, o modelo com esforço e o uso do
 * contexto; no chat de fila cada agente tem o seu LLM (e o seu contexto), então aparece o resumo deles.
 */
export function ComposerControls() {
  const providers = useCoreStore((s) => s.providers);
  const { queueId, queue, queueAgents, asksBeforePublishing } = useCurrentQueue();
  const { providerId, model, effort, permissionMode } = useSettingsStore();
  const { selectModel, selectEffort, selectPermissionMode } = useSettingsStore.getState();
  const contextTokens = useChatStore((s) => s.conversations.find((c) => c.id === s.activeConversationId)?.contextTokens ?? null);
  const contextWindow = findProvider(providers, providerId)?.models.find((m) => m.id === model)?.contextWindow ?? null;

  // A tela inicial zera a margem: lá o espaço vem da coluna, igual ao das pílulas abaixo.
  return (
    <Group justify="space-between" wrap="nowrap" mt="var(--composer-controls-gap, 6px)" px={6} data-testid="composer-controls">
      <PermissionModeMenu value={permissionMode} onChange={selectPermissionMode} asksBeforePublishing={asksBeforePublishing} />
      {/* Fila excluída: a conversa fica travada (aviso no compositor) e não há LLMs para mostrar. */}
      {queueId ? (
        queue && <QueueModelsSummary agents={queueAgents} providers={providers} />
      ) : (
        <Group gap={2} wrap="nowrap">
          <ModelSelector
            providers={providers}
            providerId={providerId}
            model={model}
            effort={effort}
            onModelChange={selectModel}
            onEffortChange={selectEffort}
          />
          <ContextRing usedTokens={contextTokens} contextWindow={contextWindow} />
        </Group>
      )}
    </Group>
  );
}
