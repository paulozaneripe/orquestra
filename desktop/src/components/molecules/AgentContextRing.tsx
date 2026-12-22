import { useShallow } from 'zustand/react/shallow';

import type { AgentProfile, ModelRef } from '../../core/types';
import { selectActiveMessages, useChatStore } from '../../stores/useChatStore';
import { findProvider, useCoreStore } from '../../stores/useCoreStore';
import { ContextRing, JudgesContextRing } from './ContextRing';

/** Contexto que o agente ocupou com cada modelo na última resposta dele nesta conversa. */
function useUsedTokens(agentId: string, models: ModelRef[]): (number | null)[] {
  return useChatStore(
    useShallow((s) => {
      const messages = selectActiveMessages(s);
      // Do fim para o começo: a última resposta do agente com este modelo costuma estar perto do fim.
      return models.map((model) => {
        for (let i = messages.length - 1; i >= 0; i--) {
          const m = messages[i];
          if (m.agentId === agentId && m.providerId === model.providerId && m.model === model.model && m.contextTokens != null)
            return m.contextTokens;
        }
        return null;
      });
    }),
  );
}

/** Anel do contexto de um agente da fila; no Revisor com vários juízes, o tooltip mostra o de cada um. */
export function AgentContextRing({ agent }: { agent: AgentProfile }) {
  const providers = useCoreStore((s) => s.providers);
  const usedTokens = useUsedTokens(agent.id, agent.models);
  const usages = agent.models.map((model, index) => {
    const info = findProvider(providers, model.providerId)?.models.find((m) => m.id === model.model);
    return {
      key: `${model.providerId}::${model.model}`,
      name: info?.name ?? model.model,
      usedTokens: usedTokens[index],
      contextWindow: info?.contextWindow ?? null,
    };
  });
  if (usages.length > 1) return <JudgesContextRing judges={usages} />;
  return <ContextRing usedTokens={usages[0]?.usedTokens ?? null} contextWindow={usages[0]?.contextWindow ?? null} />;
}
