import { useMemo } from 'react';

interface ParsedSvg {
  viewBox: string;
  fillRule?: 'evenodd' | 'nonzero';
  paths: string[];
}

/**
 * Extrai viewBox e caminhos de um SVG de ícone (fonte confiável: pacote empacotado no build).
 * Descarta width/height/cores originais: o glifo passa a ser vetorial em qualquer tamanho e herda `currentColor`.
 */
function parseIconSvg(source: string): ParsedSvg {
  const viewBox = /viewBox="([^"]+)"/.exec(source)?.[1] ?? '0 0 24 24';
  const fillRule = /fill-rule="(evenodd|nonzero)"/.exec(source)?.[1] as ParsedSvg['fillRule'];
  const paths = [...source.matchAll(/<path[^>]*?\sd="([^"]+)"/g)].map((match) => match[1]);
  return { viewBox, fillRule, paths };
}

interface VectorGlyphProps {
  /** Conteúdo bruto do SVG (import `?raw`). */
  svg: string;
  size: number;
}

export function VectorGlyph({ svg, size }: VectorGlyphProps) {
  const parsed = useMemo(() => parseIconSvg(svg), [svg]);
  return (
    <svg
      width={size}
      height={size}
      viewBox={parsed.viewBox}
      fill="currentColor"
      fillRule={parsed.fillRule}
      aria-hidden="true"
      focusable="false"
      style={{ display: 'block' }}
    >
      {parsed.paths.map((d) => (
        <path key={d} d={d} />
      ))}
    </svg>
  );
}
