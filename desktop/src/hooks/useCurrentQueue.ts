import { isWaitingForUser } from '../config/orchestration';
import { asksBeforeEachPublication, DEFAULT_QUEUE_FLOW } from '../config/queueFlow';
import type { AgentProfile, OrchestrationQueue } from '../core/types';
import { selectActiveRun, selectCurrentQueueId, useChatStore } from '../stores/useChatStore';
import { useCoreStore } from '../stores/useCoreStore';
import { agentsWithoutModel, queueModelsMissingMessage } from '../utils/agents';

/** Agentes pelos ids, na ordem (ignora ids que não existem mais). */
function resolveAgents(agentIds: string[], agents: AgentProfile[]): AgentProfile[] {
  return agentIds.map((id) => agents.find((a) => a.id === id)).filter((a): a is AgentProfile => Boolean(a));
}

/** Agentes da fila, na ordem de atuação (ignora ids que não existem mais). */
export const resolveQueueAgents = (queue: OrchestrationQueue, agents: AgentProfile[]) => resolveAgents(queue.agentIds, agents);

/** O Publicador fica na fila, mas só atua na publicação. Mesma regra de `AgentRole::acts_only_on_publish` no núcleo. */
export const actsOnlyOnPublish = (agent: AgentProfile) => agent.role === 'publisher';

/**
 * Agentes da fila divididos no Publicador: os do pedido (antes dele) e os da publicação (ele e quem vem depois, que só
 * atuam com a publicação confirmada). Sem Publicador, todos são do pedido. Mesma regra de `request_agent_ids` no núcleo.
 */
export function splitAtPublisher(queueAgents: AgentProfile[]): { requestAgents: AgentProfile[]; publicationAgents: AgentProfile[] } {
  const publisher = queueAgents.findIndex(actsOnlyOnPublish);
  if (publisher < 0) return { requestAgents: queueAgents, publicationAgents: [] };
  return { requestAgents: queueAgents.slice(0, publisher), publicationAgents: queueAgents.slice(publisher) };
}

/** Sequência legível da fila, ex.: "Planejador → Desenvolvedor → Revisor". */
export const describeSequence = (agents: AgentProfile[]) => agents.map((a) => a.name).join(' → ');

/**
 * Fila do chat em tela com os seus agentes; `queueId` nulo = chat livre. A conversa de uma fila excluída passa para a fila
 * Padrão no núcleo. `lockedReason` diz por que a conversa não pode receber mensagem (agente sem LLM), ou é nulo. Com a execução
 * esperando o usuário (plano ou bloqueio) valem os agentes dela, como no núcleo: a mensagem é um ajuste ou a resposta.
 * `asksBeforePublishing` diz se escrever no GitLab e no YouTrack pede aprovação em qualquer modo de permissão.
 */
export function useCurrentQueue() {
  const queueId = useChatStore(selectCurrentQueueId);
  const run = useChatStore(selectActiveRun);
  const queues = useCoreStore((s) => s.queues);
  const agents = useCoreStore((s) => s.agents);
  const queue = queues.find((q) => q.id === queueId) ?? null;
  const queueAgents = queue ? resolveQueueAgents(queue, agents) : [];
  const isAnsweringRun = isWaitingForUser(run);
  // Um pedido passa pelos agentes antes do Publicador: o LLM dele (e de quem vem depois) só é cobrado ao publicar.
  const actingAgents = isAnsweringRun && run ? resolveAgents(run.agentIds, agents) : splitAtPublisher(queueAgents).requestAgents;
  const lockedReason = queueModelsMissingMessage(agentsWithoutModel(actingAgents));
  // Como no núcleo: na fila, a publicação dela (sem a fila, a padrão); no chat livre, só o modo de permissão decide.
  const asksBeforePublishing = queueId !== null && asksBeforeEachPublication((queue ?? DEFAULT_QUEUE_FLOW).publication);
  return { queueId, queue, queueAgents, lockedReason, asksBeforePublishing };
}
