import type { AgentProfile } from '../core/types';

const escapeRegExp = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Um pedaço do texto: o `@Nome` de um agente ou o texto entre as menções. */
export interface MentionPart {
  text: string;
  agent?: AgentProfile;
}

/**
 * O texto separado nas menções aos agentes: `@Nome` inteiro, sem diferenciar maiúsculas, no começo ou depois de um espaço e
 * seguido de espaço, pontuação ou do fim. Um nome que começa como outro ("Dev" e "Dev Sênior") vale pelo mais longo.
 */
export function splitMentions(text: string, agents: AgentProfile[]): MentionPart[] {
  if (agents.length === 0 || !text.includes('@')) return text ? [{ text }] : [];
  const byName = new Map(agents.map((agent) => [agent.name.toLocaleLowerCase(), agent]));
  const names = [...byName.keys()].sort((a, b) => b.length - a.length).map(escapeRegExp);
  const parts = text.split(new RegExp(`(?<=^|\\s)(@(?:${names.join('|')}))(?=$|[\\s.,;:!?)])`, 'iu'));
  // Com o grupo da expressão, as menções ficam nas posições ímpares.
  return parts
    .map((part, index) => (index % 2 === 1 ? { text: part, agent: byName.get(part.slice(1).toLocaleLowerCase()) } : { text: part }))
    .filter((part) => part.text !== '');
}

/** O agente chamado com `@Nome` no texto: é ele quem atende. Agentes diferentes no mesmo texto são ambíguos: nenhum. */
export function mentionedAgent(text: string, mentionables: AgentProfile[]): AgentProfile | undefined {
  const mentioned = new Set(splitMentions(text, mentionables).flatMap(({ agent }) => agent ?? []));
  return mentioned.size === 1 ? [...mentioned][0] : undefined;
}

/** A menção que o usuário está digitando no fim do texto (`@` e o começo do nome), ou nula. */
export function typedMention(text: string): { start: number; query: string } | null {
  const match = /(^|\s)@([^\s@]*)$/u.exec(text);
  if (!match) return null;
  return { start: match.index + match[1].length, query: match[2] };
}

/** Os agentes com uma palavra do nome que começa pelo que foi digitado depois do `@` (sem espaço). */
export function mentionSuggestions(query: string, mentionables: AgentProfile[]): AgentProfile[] {
  const typed = query.toLocaleLowerCase();
  return mentionables.filter((agent) =>
    agent.name
      .toLocaleLowerCase()
      .split(/\s+/)
      .some((word) => word.startsWith(typed)),
  );
}
