import type { IssueFieldKind } from '../core/types';
import { messages } from '../i18n';

/** Nome na ficha dos campos principais (o YouTrack os chama em inglês); os outros mostram o nome do próprio YouTrack. */
export function issueFieldLabel(kind: IssueFieldKind): string | undefined {
  const labels: Partial<Record<IssueFieldKind, string>> = messages().panels.task.fields;
  return labels[kind];
}

/** Ordem dos campos na ficha: os principais primeiro, os outros na ordem do YouTrack. */
export const ISSUE_FIELD_ORDER: IssueFieldKind[] = ['state', 'priority', 'type', 'assignee', 'other'];

/** Comentário que aciona, na empresa, a revisão por IA dos MRs da tarefa (o núcleo é quem comenta; aqui só para mostrar). */
export const DEV_IA_REVIEW_COMMAND = '/dev-ia-review';

/**
 * Primeira linha do comentário com o resultado da revisão por IA ("Dev IA — Code Review Concluído"), com ou sem
 * título, negrito ou emoji na frente e com qualquer traço entre as partes.
 */
const DEV_IA_REVIEW_DONE = /^[^\p{L}\p{N}]*dev[\s-]*ia\s*[-–—:|]+\s*code\s*review\s*conclu/iu;

/** Se o comentário é o resultado da revisão por IA dos MRs (o que pede `DEV_IA_REVIEW_COMMAND`). */
export function isDevIaReviewResult(commentText: string): boolean {
  const firstLine = commentText.trimStart().split('\n', 1)[0];
  return DEV_IA_REVIEW_DONE.test(firstLine);
}

/** O que vai para o chat a partir do resultado da revisão: a imagem do comentário (a formatação fica) e o pedido de correção. */
export interface DevIaReviewChatDraft {
  text: string;
  image: File | null;
}

/** Nome da imagem do comentário anexada ao chat. */
export function devIaReviewImageName(issueKey: string): string {
  return `dev-ia-review-${issueKey}.png`;
}

/** Sem a imagem (a captura falhou), o comentário vai como texto, acima do pedido de correção. */
export function devIaReviewChatDraft(image: File | null, commentText: string): DevIaReviewChatDraft {
  const request = messages().panels.task.reviewToChatRequest;
  return image ? { text: request(true), image } : { text: `${commentText.trim()}\n\n${request(false)}`, image: null };
}
