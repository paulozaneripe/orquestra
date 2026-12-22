import type { Parent, Root, RootContent } from 'mdast';

import { splitMentions } from '../config/mentions';
import type { AgentProfile } from '../core/types';

interface MentionOptions {
  agents: AgentProfile[];
  className: string;
}

/** Só o texto corrido: um link já tem a cor dele, e o código (que não tem filhos) fica como foi escrito. */
function renderMentions(parent: Parent, options: MentionOptions): void {
  const children = parent.children as RootContent[];
  parent.children = children.flatMap((node): RootContent[] => {
    if (node.type !== 'text') {
      if ('children' in node && node.type !== 'link') renderMentions(node as Parent, options);
      return [node];
    }
    return splitMentions(node.value, options.agents).map(({ text, agent }) => {
      if (!agent) return { type: 'text', value: text };
      const mention = {
        type: 'mention',
        data: { hName: 'span', hProperties: { className: [options.className], 'data-mention': agent.id } },
        children: [{ type: 'text', value: text }],
      };
      return mention as unknown as RootContent;
    });
  }) as Parent['children'];
}

/** Plugin do remark que destaca o `@Nome` dos agentes nas respostas. */
export function remarkMentions(options: MentionOptions) {
  return (tree: Root) => renderMentions(tree, options);
}
