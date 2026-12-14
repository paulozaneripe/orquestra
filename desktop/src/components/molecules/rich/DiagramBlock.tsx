import { Loader } from '@mantine/core';

import { useMessages, type Messages } from '../../../i18n';
import { useActiveTheme } from '../../../theme/useActiveTheme';
import { renderGraphviz, renderMermaid } from '../../../utils/diagrams';
import { downloadBlob, svgBlob } from '../../../utils/download';
import classes from './RichBlock.module.css';
import { RichBlockFrame } from './RichBlockFrame';
import { useRenderedSvg } from './useRenderedSvg';

type DiagramTexts = Messages['richContent']['diagram'];

/** Os textos (título e nome do arquivo) vêm do idioma em uso na hora de desenhar. */
const RENDERERS = {
  mermaid: { render: renderMermaid, label: (t: DiagramTexts) => t.mermaidLabel, fileName: (t: DiagramTexts) => t.mermaidFileName },
  graphviz: { render: renderGraphviz, label: (t: DiagramTexts) => t.graphvizLabel, fileName: (t: DiagramTexts) => t.graphvizFileName },
} as const;

/** Diagrama desenhado a partir do texto do modelo (Mermaid ou Graphviz), com download em SVG. */
export function DiagramBlock({ code, engine }: { code: string; engine: keyof typeof RENDERERS }) {
  const t = useMessages().richContent;
  const theme = useActiveTheme();
  const renderer = RENDERERS[engine];
  const { svg, error } = useRenderedSvg(() => renderer.render(code, theme), [code, engine, theme.id]);

  return (
    <RichBlockFrame
      label={renderer.label(t.diagram)}
      code={code}
      error={error}
      onDownload={svg ? () => downloadBlob(renderer.fileName(t.diagram), svgBlob(svg)) : undefined}
      downloadLabel={t.blocks.downloadSvg}
    >
      {svg ? (
        // SVG do Mermaid (modo strict) ou do Graphviz (passado pelo DOMPurify).
        <div className={classes.visual} dangerouslySetInnerHTML={{ __html: svg }} />
      ) : (
        <Loader size="sm" type="dots" />
      )}
    </RichBlockFrame>
  );
}
