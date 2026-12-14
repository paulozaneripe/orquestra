import { findRichBlockKind } from '../../../config/richBlocks';
import { ChartBlock } from './ChartBlock';
import { CodeBlock } from './CodeBlock';
import { DiagramBlock } from './DiagramBlock';
import { QuestionCard } from './QuestionCard';
import { RepositoriesBlock } from './RepositoriesBlock';
import { useRichBlockContext } from './RichBlockContext';

/** Bloco cercado (```): desenha os formatos especiais e mostra o resto como código destacado. */
export function RichCodeBlock({ code, language }: { code: string; language: string }) {
  const { isStreaming } = useRichBlockContext();
  const kind = findRichBlockKind(language);
  if (kind === 'question') return <QuestionCard code={code} />;
  // Enquanto a mensagem chega, o texto do diagrama ainda está incompleto: mostra como código.
  if (isStreaming || kind === null) return <CodeBlock code={code} language={language} />;
  if (kind === 'chart') return <ChartBlock code={code} />;
  if (kind === 'repositories') return <RepositoriesBlock code={code} />;
  return <DiagramBlock code={code} engine={kind} />;
}
