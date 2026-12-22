import type { AgentPhase, AgentRole, PlanApproval, PublicationMode, QueueFlow, RecoveryMode, ResultApproval } from '../core/types';
import { messages } from '../i18n';

/** Escolha da fila: o nome, nas paradas do editor. */
export interface QueueFlowChoice {
  label: string;
}

/** Voltas seguidas sem o usuário, quando a fila não diz (`DEFAULT_UNATTENDED_RETURNS` no núcleo). */
const DEFAULT_UNATTENDED_RETURNS = 3;

/** Limites de voltas seguidas que uma fila aceita (`UNATTENDED_RETURNS_RANGE` no núcleo). */
export const MIN_UNATTENDED_RETURNS = 1;
export const MAX_UNATTENDED_RETURNS = 10;

/** Padrões de uma fila nova, os mesmos do núcleo: pedir a aprovação do plano e esperar o botão Publicar. */
export const DEFAULT_QUEUE_FLOW: QueueFlow = {
  planApproval: 'always',
  publication: 'onClick',
  recovery: 'orchestrator',
  maxUnattendedReturns: DEFAULT_UNATTENDED_RETURNS,
};

/** Opções de aprovação do plano, na ordem do editor (do menos ao mais controle); nomes e frases em `runs.queueFlow`. */
export const PLAN_APPROVAL_ORDER: PlanApproval[] = ['never', 'whenInDoubt', 'always'];

/** A aprovação do plano numa frase, para a apresentação da fila na conversa vazia. */
export const planApprovalSentence = (planApproval: PlanApproval) => messages().runs.queueFlow.planApprovalSentence[planApproval];

/** Opções de aprovação do resultado de um agente, na ordem do editor; nomes e frases em `runs.queueFlow.resultApproval`. */
export const RESULT_APPROVAL_ORDER: ResultApproval[] = ['never', 'whenInDoubt', 'always'];

/** A fila pode parar para o usuário aprovar o resultado do agente: o Planejador e o Publicador têm as paradas deles (plano e
 * publicação). Mesma regra de `AgentRole::has_result_approval` no núcleo. */
export const hasResultApproval = (role: AgentRole) => role === 'developer' || role === 'tester' || role === 'reviewer' || role === 'custom';

/** Aprovação do resultado do agente na fila (sem entrada, `never`). */
export const resultApprovalOf = (flow: QueueFlow, agentId: string): ResultApproval => flow.stepPolicies?.[agentId] ?? 'never';

/**
 * Regras de resultado só dos agentes que estão na fila e aceitam a parada, sem as `never` (o padrão): o que o editor envia
 * ao salvar, para o núcleo não recusar a regra de um agente que saiu da fila.
 */
export function stepPoliciesFor(policies: Record<string, ResultApproval> | undefined, agents: { id: string; role: AgentRole }[]) {
  const kept = agents.flatMap(({ id, role }) => {
    const approval = policies?.[id];
    return approval && approval !== 'never' && hasResultApproval(role) ? [[id, approval] as const] : [];
  });
  return Object.fromEntries(kept) as Record<string, ResultApproval>;
}

/** Opções de publicação, na ordem do editor; nomes e frases em `runs.queueFlow`. */
export const PUBLICATION_ORDER: PublicationMode[] = ['automatic', 'onClick', 'approveEachStep'];

/** Fases de um agente personalizado, na ordem do editor (a da fila); nomes e frases em `runs.agentEditor.phases`. */
export const AGENT_PHASE_ORDER: AgentPhase[] = ['free', 'preparation', 'development', 'validation', 'postDelivery'];

/** Opções de "Quando der errado", na ordem do editor; nomes e frases em `runs.queueFlow.recovery`. */
export const RECOVERY_ORDER: RecoveryMode[] = ['orchestrator', 'askFirst'];

/** O que a fila faz quando algo dá errado (sem o campo, o Orquestrador resolve, como o núcleo). */
export const recoveryOf = (flow: QueueFlow): RecoveryMode => flow.recovery ?? 'orchestrator';

/** Quantas voltas seguidas a fila dá sem o usuário antes de esperar a decisão dele. */
export const unattendedReturnsOf = (flow: QueueFlow) => flow.maxUnattendedReturns ?? DEFAULT_UNATTENDED_RETURNS;

/** Escrever no GitLab e no YouTrack pede aprovação em qualquer modo. Mesma regra de `PublicationMode::publishing_approval` no núcleo. */
export const asksBeforeEachPublication = (publication: PublicationMode) => publication === 'approveEachStep';
