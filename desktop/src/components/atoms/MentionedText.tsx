import { splitMentions } from '../../config/mentions';
import { useCoreStore } from '../../stores/useCoreStore';
import classes from './MentionedText.module.css';

/** A classe do `@Nome` de um agente, também para o texto em Markdown. */
export const MENTION_CLASS = classes.mention;

/** Texto simples com o `@Nome` dos agentes na cor de link. */
export function MentionedText({ text }: { text: string }) {
  const agents = useCoreStore((s) => s.agents);
  return splitMentions(text, agents).map((part, index) =>
    part.agent ? (
      <span key={index} className={MENTION_CLASS} data-mention={part.agent.id}>
        {part.text}
      </span>
    ) : (
      part.text
    ),
  );
}
