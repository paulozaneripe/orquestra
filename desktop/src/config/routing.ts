import type { AfterRecipient, AgentProfile, PermissionMode, ResumeOption, RouteChoice, RouteNote } from '../core/types';
import type { Messages } from '../i18n';
import type { MessageTarget } from '../stores/useChatStore';
import { afterRecipientFor, type MessageRecipient } from './orchestration';

/** Com quem a execução parada pode continuar, como a escolha automática recebe. */
export const resumeOptionsOf = (recipients: MessageRecipient[]): ResumeOption[] =>
  recipients.map(({ agentId, modes }) => ({ agentId, modes }));

/** O pedido novo pela fila inteira, do início. */
export const WHOLE_QUEUE_CHOICE: RouteChoice = { kind: 'wholeQueue', readOnly: false };

interface MentionContext {
  /** O agente atende um pedido novo (está na fila antes do Publicador). */
  handlesNewRequests: boolean;
  /** Com quem a execução parada pode continuar, e em que modos. */
  recipients: MessageRecipient[];
  /** O agente em que a execução parou (falha ou interrupção) e como ela segue depois dele. */
  stopped: { agentId: string; after: AfterRecipient } | null;
}

/**
 * O que vale para um agente chamado com @ quando o texto não diz o que vem depois: só ele atua. O agente em que a execução
 * parou retoma de onde estava; num bloqueio, o agente resolve e o Desenvolvedor retoma; com outro agente parado, a execução
 * volta a ele depois.
 */
export function mentionDefault(agentId: string, { handlesNewRequests, recipients, stopped }: MentionContext): RouteChoice {
  const recipient = recipients.find((entry) => entry.agentId === agentId);
  const resume = (after: AfterRecipient): RouteChoice => ({ kind: 'resume', agentId, after, readOnly: false });
  if (stopped?.agentId === agentId) return resume(stopped.after);
  if (recipient?.modes.includes('resolveBlocker')) return resume('resolveBlocker');
  if (recipient && (stopped || !handlesNewRequests)) return resume(afterRecipientFor(recipient, 'returnToPrevious'));
  return { kind: 'onlyAgent', agentId, readOnly: false };
}

/** Para onde a mensagem vai com a escolha: continuar a execução parada, só uma parte da fila ou a fila inteira. */
export function routeTargetOf(choice: RouteChoice, note?: RouteNote): MessageTarget {
  const routing = note && { routing: note };
  if (choice.kind === 'resume' && choice.agentId)
    return { resumeAgentId: choice.agentId, afterRecipient: choice.after ?? 'followQueue', ...routing };
  const readOnly = choice.readOnly || undefined;
  if (choice.kind !== 'resume' && choice.kind !== 'wholeQueue' && choice.agentId)
    return { scope: { agentId: choice.agentId, reach: choice.kind }, readOnly, ...routing };
  return { readOnly, ...routing };
}

/**
 * A escolha espera o Começar: no modo "Perguntar sempre", quem aprova cada ação aprova também o começo de um pedido que
 * altera arquivos (só a consulta não altera). Nos outros modos, começa direto.
 */
export const waitsForStart = (choice: RouteChoice, permissionMode: PermissionMode) => permissionMode === 'ask' && !choice.readOnly;

/** A escolha numa frase curta: "Planejador · só ele · sem alterar arquivos", "Fila inteira", "Testador · segue a fila". */
export function routeChoiceLabel(choice: RouteChoice, agents: AgentProfile[], m: Messages['runs']): string {
  const name = agents.find((agent) => agent.id === choice.agentId)?.name ?? choice.agentId ?? '';
  const parts =
    choice.kind === 'wholeQueue'
      ? [m.routeTarget.wholeQueue]
      : choice.kind === 'resume'
        ? [name, m.routeTarget.after[choice.after ?? 'followQueue']]
        : [name, m.routeTarget.reach[choice.kind]];
  if (choice.readOnly) parts.push(m.autoRouting.withoutChangingFiles);
  return parts.join(' · ');
}
