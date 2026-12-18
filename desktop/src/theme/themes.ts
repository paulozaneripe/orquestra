/**
 * Catálogo de temas: fonte única. O `id` é persistido nas preferências e nunca deve ser renomeado;
 * apenas `label` pode mudar.
 */
import type { Messages } from '../i18n';

export type ThemeScheme = 'light' | 'dark';

export interface ThemePalette {
  sidebar: string;
  main: string;
  surface: string;
  surfaceHover: string;
  bubble: string;
  border: string;
  text: string;
  textDimmed: string;
  accent: string;
  codeBg: string;
}

export interface AppThemeDefinition {
  id: string;
  /** Nome exibido: os temas do Orquestra são traduzidos; os populares (Dracula, Nord...) mantêm o nome próprio. */
  label: (m: Messages) => string;
  scheme: ThemeScheme;
  palette: ThemePalette;
}

/** Destaque da identidade do Orquestra (temas Claro e Grafite e ícone do programa: scripts/generate-icon.py). */
export const BRAND_ACCENT = '#2F81F7';

// prettier-ignore
export const THEMES: AppThemeDefinition[] = [
  {
    id: 'light',
    label: (m) => m.settings.appearance.themeNames.light,
    scheme: 'light',
    palette: {
      // Fundo cinza com cartões, campos e bolhas brancos: cada bloco se destaca do fundo.
      sidebar: '#E8E8E8', main: '#F3F3F3', surface: '#FFFFFF', surfaceHover: '#DEDEDE', bubble: '#FFFFFF',
      border: '#D7D7D7', text: '#111111', textDimmed: '#585858', accent: BRAND_ACCENT, codeBg: '#FAFAFA',
    },
  },
  {
    id: 'gpt-dark',
    label: (m) => m.settings.appearance.themeNames.graphite,
    scheme: 'dark',
    palette: {
      sidebar: '#181818', main: '#212121', surface: '#303030', surfaceHover: '#2A2A2A', bubble: '#303030',
      border: '#3A3A3A', text: '#ECECEC', textDimmed: '#A3A3A3', accent: BRAND_ACCENT, codeBg: '#0D0D0D',
    },
  },
  {
    id: 'dracula',
    label: () => 'Dracula',
    scheme: 'dark',
    palette: {
      sidebar: '#21222C', main: '#282A36', surface: '#343746', surfaceHover: '#3A3C4E', bubble: '#44475A',
      border: '#44475A', text: '#F8F8F2', textDimmed: '#A0A6C8', accent: '#BD93F9', codeBg: '#1E1F29',
    },
  },
  {
    id: 'one-dark',
    label: () => 'One Dark',
    scheme: 'dark',
    palette: {
      sidebar: '#21252B', main: '#282C34', surface: '#2F343D', surfaceHover: '#353B45', bubble: '#3E4451',
      border: '#3E4451', text: '#C0C5CF', textDimmed: '#92969F', accent: '#61AFEF', codeBg: '#1E2227',
    },
  },
  {
    id: 'nord',
    label: () => 'Nord',
    scheme: 'dark',
    palette: {
      sidebar: '#272C36', main: '#2E3440', surface: '#3B4252', surfaceHover: '#434C5E', bubble: '#434C5E',
      border: '#4C566A', text: '#ECEFF4', textDimmed: '#AEB7C6', accent: '#88C0D0', codeBg: '#242933',
    },
  },
  {
    id: 'tokyo-night',
    label: () => 'Tokyo Night',
    scheme: 'dark',
    palette: {
      sidebar: '#16161E', main: '#1A1B26', surface: '#24283B', surfaceHover: '#292E42', bubble: '#292E42',
      border: '#2F3549', text: '#D0D7F7', textDimmed: '#8E96BA', accent: '#7AA2F7', codeBg: '#13131A',
    },
  },
  {
    id: 'catppuccin-mocha',
    label: () => 'Catppuccin Mocha',
    scheme: 'dark',
    palette: {
      sidebar: '#181825', main: '#1E1E2E', surface: '#313244', surfaceHover: '#45475A', bubble: '#313244',
      border: '#45475A', text: '#CDD6F4', textDimmed: '#A6ADC8', accent: '#CBA6F7', codeBg: '#11111B',
    },
  },
  {
    id: 'github-dark',
    label: () => 'GitHub Dark',
    scheme: 'dark',
    palette: {
      sidebar: '#010409', main: '#0D1117', surface: '#161B22', surfaceHover: '#1F2630', bubble: '#21262D',
      border: '#30363D', text: '#E6EDF3', textDimmed: '#8B949E', accent: '#2F81F7', codeBg: '#010409',
    },
  },
];

export const DEFAULT_THEME_ID = 'gpt-dark';

export function findTheme(themeId: string): AppThemeDefinition {
  return THEMES.find((t) => t.id === themeId) ?? THEMES.find((t) => t.id === DEFAULT_THEME_ID)!;
}
