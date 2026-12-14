import { messages } from '../i18n';

/** Opções do ECharts vindas do modelo, como JSON (sem funções). */
export type ChartOption = Record<string, unknown>;

export function parseChartOption(code: string): ChartOption {
  const option: unknown = JSON.parse(code);
  if (!option || typeof option !== 'object' || Array.isArray(option)) throw new Error(messages().richContent.chart.notAnObject);
  return option as ChartOption;
}

/**
 * O tooltip do ECharts monta HTML a partir do texto do modelo; em richText ele desenha só texto.
 * O fundo fica transparente para seguir o tema do app.
 */
export function toSafeChartOption(option: ChartOption): ChartOption {
  const asRichText = (tooltip: unknown) => ({ ...(tooltip as object), renderMode: 'richText' });
  const { tooltip } = option;
  return {
    backgroundColor: 'transparent',
    ...option,
    ...(tooltip !== undefined && { tooltip: Array.isArray(tooltip) ? tooltip.map(asRichText) : asRichText(tooltip) }),
  };
}

/** Altura pedida pelo modelo (campo extra "height" em pixels) ou a padrão. */
export function chartHeight(option: ChartOption): number {
  const height = Number(option.height);
  return Number.isFinite(height) && height >= 160 && height <= 900 ? height : 340;
}
