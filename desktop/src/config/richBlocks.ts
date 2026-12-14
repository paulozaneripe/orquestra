/**
 * Blocos de código que o chat desenha em vez de mostrar como código. Fonte única no app: os mesmos nomes
 * são ensinados aos modelos pela instrução do núcleo (core/src/application/response_format.rs; o bloco
 * `repositories` só pelo Planejador, em core/src/domain/repository.rs).
 */
export const RICH_BLOCK_LANGUAGES = {
  mermaid: ['mermaid'],
  graphviz: ['dot', 'graphviz'],
  chart: ['chart', 'echarts'],
  question: ['question'],
  repositories: ['repositories'],
} as const;

export type RichBlockKind = keyof typeof RICH_BLOCK_LANGUAGES;

export function findRichBlockKind(language: string): RichBlockKind | null {
  const entry = Object.entries(RICH_BLOCK_LANGUAGES).find(([, names]) => (names as readonly string[]).includes(language));
  return entry ? (entry[0] as RichBlockKind) : null;
}
