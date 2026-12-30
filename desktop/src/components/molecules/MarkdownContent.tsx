import 'katex/dist/katex.min.css';

import { Children, isValidElement, memo, type ReactElement, type ReactNode } from 'react';
import ReactMarkdown, { defaultUrlTransform } from 'react-markdown';
import rehypeKatex from 'rehype-katex';
import remarkGfm from 'remark-gfm';
import remarkMath from 'remark-math';

import type { AgentProfile } from '../../core/types';
import { remarkAllowedHtml } from '../../utils/markdownHtml';
import { remarkMentions } from '../../utils/markdownMentions';
import { MENTION_CLASS } from '../atoms/MentionedText';
import classes from './MarkdownContent.module.css';
import { ChatLink } from './ChatLink';
import { RichCodeBlock } from './rich/RichCodeBlock';

/** Imagens embutidas (base64) são aceitas; o restante segue a regra segura do react-markdown. */
const INLINE_IMAGE = /^data:image\/(png|jpe?g|gif|webp|svg\+xml);base64,/i;
const transformUrl = (url: string) => (INLINE_IMAGE.test(url) ? url : defaultUrlTransform(url));

/**
 * Fórmula só entre `$$`: com `$` sozinho, dois valores em reais na mesma linha ("R$ 48,52 e R$ 51,48") viravam uma
 * fórmula, com o texto entre eles em itálico e sem espaços.
 */
const MATH_OPTIONS = { singleDollarTextMath: false };

/** Sem agentes a destacar (a mesma lista entre renderizações). */
const NO_AGENTS: AgentProfile[] = [];

type CodeElement = ReactElement<{ className?: string; children?: ReactNode }>;

/** Bloco ``` vira RichCodeBlock com a linguagem e o texto do código. */
function FencedBlock({ children }: { children?: ReactNode }) {
  const child = Children.toArray(children)[0];
  if (!isValidElement(child)) return <pre>{children}</pre>;
  const { className, children: text } = (child as CodeElement).props;
  const language = /language-([\w+#.-]+)/.exec(className ?? '')?.[1]?.toLowerCase() ?? '';
  return <RichCodeBlock language={language} code={String(text ?? '').replace(/\n$/, '')} />;
}

/**
 * Renderiza respostas de LLM: Markdown (GFM), fórmulas entre `$$` (KaTeX), código destacado e os blocos desenhados
 * (diagramas, gráficos, perguntas). O HTML não é interpretado, salvo o pouco que os comentários do YouTrack e os relatos
 * usam (`remarkAllowedHtml`): cor em `<span>`, `<details>`/`<summary>`, `<br>` e ênfases. `mentionAgents`: os agentes cujo
 * `@Nome` fica na cor de link (na conversa).
 */
export const MarkdownContent = memo(function MarkdownContent({
  content,
  mentionAgents = NO_AGENTS,
}: {
  content: string;
  mentionAgents?: AgentProfile[];
}) {
  return (
    <div className={classes.markdown}>
      <ReactMarkdown
        remarkPlugins={[
          remarkGfm,
          [remarkMath, MATH_OPTIONS],
          remarkAllowedHtml,
          [remarkMentions, { agents: mentionAgents, className: MENTION_CLASS }],
        ]}
        // Modelos escrevem acentos dentro de fórmulas; o KaTeX desenha e não precisa avisar no console.
        rehypePlugins={[[rehypeKatex, { strict: 'ignore' }]]}
        urlTransform={transformUrl}
        components={{
          a: ({ node: _node, ...props }) => <ChatLink {...props} />,
          pre: ({ children }) => <FencedBlock>{children}</FencedBlock>,
          table: ({ node: _node, ...props }) => (
            <div className={classes.tableWrap}>
              <table {...props} />
            </div>
          ),
          img: ({ node: _node, alt, ...props }) => <img {...props} alt={alt ?? ''} loading="lazy" />,
        }}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
});
