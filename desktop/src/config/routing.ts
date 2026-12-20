import type { AgentProfile, PermissionMode, ResumeOption, RouteChoice, RouteNote } from '../core/types';
import type { Messages } from '../i18n';
import type { MessageTarget } from '../stores/useChatStore';
import type { MessageRecipient } from './orchestration';

/** As opções de continuar a execução parada que o "Para:" oferece, como a escolha automática as recebe. */
export const resumeOptionsOf = (recipients: MessageRecipient[]): ResumeOption[] =>
  recipients.map(({ agentId, modes }) => ({ agentId, modes }));

/** Para onde a mensagem vai com a escolha: continuar a execução parada, só uma parte da fila ou a fila inteira. */
export function routeTargetOf(choice: RouteChoice, note?: RouteNote): MessageTarget {
  const routing = note && { routing: note };
  if (choice.kind === 'resume' && choice.agentId)
    return { resumeAgentId: choice.agentId, afterRecipient: choice.after ?? 'followQueue', ...routing };
  const readOnly = choice.readOnly || undefined;
  if ((choice.kind === 'onlyAgent' || choice.kind === 'upToAgent') && choice.agentId)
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
      ? [m.requestScope.wholeQueue]
      : choice.kind === 'resume'
        ? [name, m.resumeRecipient.after[choice.after ?? 'followQueue'].badge]
        : [name, m.requestScope.reach[choice.kind].badge];
  if (choice.readOnly) parts.push(m.autoRouting.withoutChangingFiles);
  return parts.join(' · ');
}
