import type { PlanApproval, PublicationMode, QueueFlow } from '../core/types';
import { messages } from '../i18n';

/** Escolha da fila: o nome e a frase de apoio, nas paradas da linha do tempo do editor. */
export interface QueueFlowChoice {
  label: string;
  description: string;
}

/** Padrões de uma fila nova, os mesmos do núcleo: pedir a aprovação do plano e esperar o botão Publicar. */
export const DEFAULT_QUEUE_FLOW: QueueFlow = { planApproval: 'always', publication: 'onClick' };

/** Opções de aprovação do plano, na ordem do editor (do menos ao mais controle); nomes e frases em `runs.queueFlow`. */
export const PLAN_APPROVAL_ORDER: PlanApproval[] = ['never', 'whenInDoubt', 'always'];

/** A aprovação do plano numa frase, para a apresentação da fila na conversa vazia. */
export const planApprovalSentence = (planApproval: PlanApproval) => messages().runs.queueFlow.planApprovalSentence[planApproval];

/** Opções de publicação, na ordem do editor; nomes e frases em `runs.queueFlow`. */
export const PUBLICATION_ORDER: PublicationMode[] = ['automatic', 'onClick', 'approveEachStep'];

/** Escrever no GitLab e no YouTrack pede aprovação em qualquer modo. Mesma regra de `PublicationMode::publishing_approval` no núcleo. */
export const asksBeforeEachPublication = (publication: PublicationMode) => publication === 'approveEachStep';
