import { Mark } from '@tiptap/core';
import Mention from '@tiptap/extension-mention';

import { textTone } from '../../../utils/markdownHtml';

/** `<span style="color:...">` no começo do texto: a cor que os comentários do YouTrack usam nos títulos do checklist. */
const COLOR_SPAN_OPENING = /^<span\s+style\s*=\s*(["'])\s*color\s*:\s*([^;"'<>]+?)\s*;?\s*\1\s*>/i;
const SPAN_CLOSING = '</span>';

/**
 * Texto colorido do comentário (`<span style="color:...">`): o Visual mostra a cor e o Markdown devolve o mesmo span, para
 * editar no Visual sem perder as cores do checklist.
 */
export const ColoredText = Mark.create({
  name: 'coloredText',

  addAttributes() {
    return {
      color: {
        default: null,
        parseHTML: (element) => element.style.color || null,
        // O tom leva a mesma correção de contraste das mensagens (`MarkdownContent.module.css`): o quase branco no claro.
        renderHTML: (attributes) => {
          if (!attributes.color) return {};
          const tone = textTone(String(attributes.color).trim().toLowerCase());
          return { style: `color: ${attributes.color}`, ...(tone && { 'data-text-tone': tone }) };
        },
      },
    };
  },

  parseHTML() {
    return [{ tag: 'span[style]', getAttrs: (element) => ((element as HTMLElement).style.color ? null : false) }];
  },

  renderHTML({ HTMLAttributes }) {
    return ['span', HTMLAttributes, 0];
  },

  parseMarkdown(token, helpers) {
    return helpers.applyMark(this.name, helpers.parseInline(token.tokens || []), { color: token.color });
  },

  renderMarkdown(node, helpers) {
    return `<span style="color:${node.attrs?.color};">${helpers.renderChildren(node)}</span>`;
  },

  markdownTokenizer: {
    name: 'coloredText',
    level: 'inline',
    start: (src) => src.search(/<span\s+style/i),
    tokenize(src, _tokens, lexer) {
      const opening = COLOR_SPAN_OPENING.exec(src);
      if (!opening) return undefined;
      const end = src.toLowerCase().indexOf(SPAN_CLOSING, opening[0].length);
      if (end < 0) return undefined;
      const text = src.slice(opening[0].length, end);
      return {
        type: 'coloredText',
        raw: src.slice(0, end + SPAN_CLOSING.length),
        text,
        color: opening[2],
        tokens: lexer.inlineTokens(text),
      };
    },
  },
});

/** Menção do YouTrack: no Visual, a etiqueta com o nome; no Markdown, `@login`, que o YouTrack transforma em menção. */
export const YoutrackMention = Mention.extend({
  renderMarkdown(node) {
    return `@${node.attrs?.id ?? ''}`;
  },
});
