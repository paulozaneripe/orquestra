import type { AgentProfile, ModelRef, ModelSource } from '../core/types';
import { messages } from '../i18n';

/** Mesmo provedor e modelo (o esforço não conta). */
export const sameModelRef = (a: ModelRef, b: ModelRef) => a.providerId === b.providerId && a.model === b.model;

/**
 * LLMs próprios do agente ao trocar de onde vem o LLM: no específico, o global é o ponto de partida (se ainda não houver
 * um); no global, só o painel do Revisor guarda LLMs (os juízes extras, sem repetir o global).
 */
export function modelsForSource(next: ModelSource, models: ModelRef[], globalModel: ModelRef | null, maxModels: number): ModelRef[] {
  const isJudgePanel = maxModels > 1;
  if (next === 'specific') return models.length === 0 && globalModel ? [globalModel] : models;
  if (!isJudgePanel) return [];
  return (globalModel ? models.filter((m) => !sameModelRef(m, globalModel)) : models).slice(0, maxModels - 1);
}

/** Agentes que ainda não têm LLM: com algum deles a fila não conversa. */
export const agentsWithoutModel = (agents: AgentProfile[]) => agents.filter((a) => a.models.length === 0);

/** Aviso da fila com agentes sem LLM; o mesmo texto da recusa do núcleo (`missing_queue_models_message`): os que usam o
 * global pedem o global; os de LLM específico, pelo nome. */
export function queueModelsMissingMessage(agents: AgentProfile[]): string | null {
  const needsGlobal = agents.some((a) => a.usesGlobalModel);
  const names = agents.filter((a) => !a.usesGlobalModel).map((a) => a.name);
  const specific = specificAgentsPhrase(names);
  const t = messages().runs.agents;
  if (!specific) return needsGlobal ? t.missingGlobal : null;
  return needsGlobal ? t.missingGlobalAndSpecific(specific) : t.missingSpecific(specific);
}

function specificAgentsPhrase(names: string[]): string | null {
  if (names.length === 0) return null;
  const t = messages().runs.agents;
  return names.length === 1 ? t.oneAgent(names[0]) : t.manyAgents(names);
}

/** Rótulo do botão de edição: tudo nos personalizados; LLM e instruções adicionais nos padrão. */
export function agentEditLabel(agent: AgentProfile): string {
  const t = messages().runs.agents;
  return agent.isBuiltIn ? t.configure : t.edit;
}

/** Quem resolve os bloqueios do Desenvolvedor: o agente logo antes dele (mesma regra de `blocker_resolver` no núcleo). */
export function blockerResolver(queueAgents: AgentProfile[]): AgentProfile | null {
  const developerIndex = queueAgents.findIndex((a) => a.role === 'developer');
  return developerIndex > 0 ? queueAgents[developerIndex - 1] : null;
}
