import type { AgentProfile, RequestReach, RequestScope } from '../core/types';

/** Como cada alcance aparece no menu "Para:", na ordem (textos em `runs.requestScope.reach`). */
export const REQUEST_REACH_ORDER: RequestReach[] = ['onlyAgent', 'upToAgent'];

const escapeRegExp = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** O texto menciona o agente: `@Nome` inteiro, sem diferenciar maiúsculas, seguido de espaço, pontuação ou do fim. */
const mentions = (text: string, agent: AgentProfile) => new RegExp(`(^|\\s)@${escapeRegExp(agent.name)}(?=$|[\\s.,;:!?])`, 'iu').test(text);

/**
 * O escopo de um pedido novo: o escolhido no "Para:" ou, sem escolha, o `@Nome` de um agente do pedido no texto (só ele
 * atua). Menções a agentes diferentes são ambíguas: o pedido vai para a fila inteira.
 */
export function requestScopeFor(chosen: RequestScope | null, text: string, requestAgents: AgentProfile[]): RequestScope | undefined {
  if (chosen) return chosen;
  const mentioned = requestAgents.filter((agent) => mentions(text, agent));
  if (mentioned.length !== 1) return undefined;
  return { agentId: mentioned[0].id, reach: 'onlyAgent' };
}

/** A menção que o usuário está digitando no fim do texto (`@` e o começo do nome), ou nula. */
export function typedMention(text: string): { start: number; query: string } | null {
  const match = /(^|\s)@([^\s@]*)$/u.exec(text);
  if (!match) return null;
  return { start: match.index + match[1].length, query: match[2] };
}

/** Os agentes do pedido com uma palavra do nome que começa pelo que foi digitado depois do `@` (sem espaço). */
export function mentionSuggestions(query: string, requestAgents: AgentProfile[]): AgentProfile[] {
  const typed = query.toLocaleLowerCase();
  return requestAgents.filter((agent) =>
    agent.name
      .toLocaleLowerCase()
      .split(/\s+/)
      .some((word) => word.startsWith(typed)),
  );
}
