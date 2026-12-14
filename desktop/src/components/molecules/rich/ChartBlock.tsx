import { Loader } from '@mantine/core';
import { useEffect, useMemo, useRef, useState } from 'react';

import { useMessages } from '../../../i18n';
import { useActiveTheme } from '../../../theme/useActiveTheme';
import { chartHeight, parseChartOption, toSafeChartOption } from '../../../utils/charts';
import { downloadBlob, svgBlob } from '../../../utils/download';
import { errorMessage } from '../../../utils/errors';
import { RichBlockFrame } from './RichBlockFrame';

type EChartsInstance = ReturnType<typeof import('echarts').init>;

/** Gráfico do ECharts a partir do JSON de opções do modelo; acompanha o tamanho e o tema do app. */
export function ChartBlock({ code }: { code: string }) {
  const t = useMessages().richContent;
  const theme = useActiveTheme();
  const containerRef = useRef<HTMLDivElement>(null);
  const chartRef = useRef<EChartsInstance | null>(null);
  const [isReady, setIsReady] = useState(false);
  const [renderError, setRenderError] = useState<string | null>(null);

  const parsed = useMemo(() => {
    try {
      return { option: parseChartOption(code), error: null };
    } catch (error) {
      return { option: null, error: errorMessage(error) };
    }
  }, [code]);

  useEffect(() => {
    const container = containerRef.current;
    if (!parsed.option || !container) return;
    let isCurrent = true;
    let resizeObserver: ResizeObserver | null = null;
    import('echarts')
      .then((echarts) => {
        if (!isCurrent) return;
        const chart = echarts.init(container, theme.scheme === 'dark' ? 'dark' : undefined, { renderer: 'svg' });
        chart.setOption(toSafeChartOption(parsed.option));
        chartRef.current = chart;
        resizeObserver = new ResizeObserver(() => chart.resize());
        resizeObserver.observe(container);
        setIsReady(true);
      })
      .catch((error) => isCurrent && setRenderError(errorMessage(error)));
    return () => {
      isCurrent = false;
      resizeObserver?.disconnect();
      chartRef.current?.dispose();
      chartRef.current = null;
    };
  }, [parsed.option, theme.scheme]);

  const download = () => {
    const svg = chartRef.current?.renderToSVGString();
    if (svg) downloadBlob(t.chart.fileName, svgBlob(svg));
  };

  const error = parsed.error ?? renderError;
  return (
    <RichBlockFrame
      label={t.chart.label}
      code={code}
      error={error}
      onDownload={isReady ? download : undefined}
      downloadLabel={t.blocks.downloadSvg}
    >
      {!isReady && <Loader size="sm" type="dots" />}
      <div ref={containerRef} style={{ width: '100%', height: parsed.option ? chartHeight(parsed.option) : 0 }} />
    </RichBlockFrame>
  );
}
