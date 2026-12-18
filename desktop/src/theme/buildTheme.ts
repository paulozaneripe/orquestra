import {
  Alert,
  createTheme,
  SegmentedControl,
  type CSSVariablesResolver,
  type MantineColorsTuple,
  type MantineThemeOverride,
} from '@mantine/core';

import type { AppThemeDefinition, ThemePalette } from './themes';

function hexToRgb(hex: string): [number, number, number] {
  const value = parseInt(hex.replace('#', ''), 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

/** Mistura duas cores hex; `weight` é a proporção de `b` (0..1). */
export function mix(a: string, b: string, weight: number): string {
  const [r1, g1, b1] = hexToRgb(a);
  const [r2, g2, b2] = hexToRgb(b);
  const channel = (x: number, y: number) =>
    Math.round(x + (y - x) * weight)
      .toString(16)
      .padStart(2, '0');
  return `#${channel(r1, r2)}${channel(g1, g2)}${channel(b1, b2)}`;
}

/** Gera os 10 tons do Mantine a partir da cor base (índice 5 = cor base). */
function shadesOf(base: string): MantineColorsTuple {
  const lighter = [0.9, 0.78, 0.62, 0.45, 0.22].map((w) => mix(base, '#ffffff', w));
  const darker = [0.12, 0.24, 0.36, 0.48].map((w) => mix(base, '#000000', w));
  return [...lighter, base, ...darker] as unknown as MantineColorsTuple;
}

/** Paleta `dark` do Mantine derivada das superfícies do tema (texto -> fundo mais escuro). */
function darkShadesOf(p: ThemePalette): MantineColorsTuple {
  return [
    p.text,
    mix(p.text, p.textDimmed, 0.5),
    p.textDimmed,
    mix(p.textDimmed, p.border, 0.5),
    mix(p.border, p.textDimmed, 0.25),
    p.border,
    p.surface,
    p.main,
    p.sidebar,
    mix(p.sidebar, '#000000', 0.3),
  ] as unknown as MantineColorsTuple;
}

export function buildMantineTheme(definition: AppThemeDefinition): MantineThemeOverride {
  const { palette } = definition;
  return createTheme({
    primaryColor: 'accent',
    primaryShade: 5,
    autoContrast: true,
    colors: {
      accent: shadesOf(palette.accent),
      ...(definition.scheme === 'dark' ? { dark: darkShadesOf(palette) } : {}),
    },
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, -apple-system, 'Helvetica Neue', Arial, sans-serif",
    fontFamilyMonospace: "'Cascadia Code', 'JetBrains Mono', Consolas, 'Courier New', monospace",
    headings: { fontFamily: "'Segoe UI Variable Display', 'Segoe UI', system-ui, sans-serif", fontWeight: '600' },
    defaultRadius: 'md',
    cursorType: 'pointer',
    components: {
      // O ícone (20px) fica no topo por padrão; com mensagens curtas o texto ficava desalinhado dele.
      Alert: Alert.extend({ styles: { wrapper: { alignItems: 'center' } } }),
      // No claro, o trilho padrão (quase branco e sem borda) some no fundo: cinza da lateral, com borda (o do switch
      // desligado está no global.css).
      ...(definition.scheme === 'light'
        ? {
            SegmentedControl: SegmentedControl.extend({
              styles: { root: { background: palette.sidebar, border: `1px solid ${palette.border}` } },
            }),
          }
        : {}),
    },
  });
}

/** Variáveis CSS do app (prefixo --o-), iguais nos dois esquemas porque cada tema já define o seu. */
export function buildCssVariablesResolver(definition: AppThemeDefinition): CSSVariablesResolver {
  const { palette: p } = definition;
  const variables = {
    '--o-sidebar-bg': p.sidebar,
    '--o-main-bg': p.main,
    '--o-surface': p.surface,
    '--o-surface-hover': p.surfaceHover,
    '--o-bubble-bg': p.bubble,
    '--o-border': p.border,
    '--o-text': p.text,
    '--o-text-dimmed': p.textDimmed,
    '--o-accent': p.accent,
    '--o-code-bg': p.codeBg,
    // A bolha branca do claro precisa de borda para sair do fundo cinza; nos escuros ela já contrasta pela cor.
    '--o-bubble-border': definition.scheme === 'light' ? p.border : 'transparent',
    // Raio do campo de mensagem: a coluna da conversa fica dentro da parte reta dele, sem passar sob os cantos.
    '--o-composer-radius': '28px',
    '--o-composer-shadow': definition.scheme === 'light' ? '0 4px 16px rgba(0,0,0,.06), 0 0 1px rgba(0,0,0,.25)' : 'none',
    // Botões que flutuam sobre a conversa (ir ao fim): no escuro a sombra precisa ser bem mais forte para destacar do fundo.
    '--o-floating-shadow':
      definition.scheme === 'light'
        ? '0 4px 14px rgba(0,0,0,.14), 0 1px 3px rgba(0,0,0,.12)'
        : '0 6px 18px rgba(0,0,0,.55), 0 2px 5px rgba(0,0,0,.4)',
    '--mantine-color-body': p.main,
    '--mantine-color-text': p.text,
    '--mantine-color-dimmed': p.textDimmed,
    '--mantine-color-default-border': p.border,
    // No claro, as cores do Mantine somem no branco: os ícones cinza (botões "subtle" e selos "light") ficam no preto do
    // texto, como ficam brancos nos escuros; os avisos em amarelo (LLM não definido, contexto quase cheio) e o verde dos
    // selos e opções "light" (Conectado, Verified) ficam mais escuros.
    ...(definition.scheme === 'light'
      ? {
          '--mantine-color-gray-light-color': p.text,
          '--mantine-color-yellow-text': '#9A6700',
          '--mantine-color-green-light-color': '#237A35',
        }
      : {}),
  };
  return () => ({ variables: {}, light: variables, dark: variables });
}
