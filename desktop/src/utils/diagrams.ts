import DOMPurify from 'dompurify';

import { messages } from '../i18n';
import type { AppThemeDefinition } from '../theme/themes';

let mermaidRenderCount = 0;

/**
 * Desenha Mermaid com o modo seguro da biblioteca (strict: sem scripts nem cliques). A biblioteca é carregada
 * só quando a primeira resposta com diagrama aparece.
 */
export async function renderMermaid(code: string, theme: AppThemeDefinition): Promise<string> {
  const { default: mermaid } = await import('mermaid');
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: 'strict',
    theme: theme.scheme === 'dark' ? 'dark' : 'default',
    fontFamily: 'inherit',
  });
  // Valida antes: com erro, render deixaria um desenho de erro solto no documento.
  await mermaid.parse(code);
  const { svg } = await mermaid.render(`orquestra-mermaid-${++mermaidRenderCount}`, code);
  return svg;
}

type VizInstance = Awaited<ReturnType<typeof import('@viz-js/viz').instance>>;
let vizInstance: Promise<VizInstance> | null = null;

/**
 * Desenha Graphviz (DOT) com as cores do tema como padrão; o DOT do modelo ainda pode definir as suas.
 * O SVG passa pelo DOMPurify sem links: o DOT aceita URLs em nós e arestas.
 */
export async function renderGraphviz(code: string, theme: AppThemeDefinition): Promise<string> {
  vizInstance ??= import('@viz-js/viz').then((viz) => viz.instance());
  const viz = await vizInstance;
  const { text, border } = theme.palette;
  const result = viz.render(code, {
    format: 'svg',
    graphAttributes: { bgcolor: 'transparent', color: border, fontcolor: text, fontname: 'Helvetica' },
    nodeAttributes: { color: text, fontcolor: text, fontname: 'Helvetica' },
    edgeAttributes: { color: text, fontcolor: text, fontname: 'Helvetica' },
  });
  if (result.status !== 'success') {
    throw new Error(result.errors.map((e) => e.message).join(' ') || messages().richContent.diagram.invalidDot);
  }
  return DOMPurify.sanitize(result.output, { USE_PROFILES: { svg: true, svgFilters: true }, FORBID_TAGS: ['a'] });
}
