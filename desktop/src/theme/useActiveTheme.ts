import { useSettingsStore } from '../stores/useSettingsStore';
import { findTheme } from './themes';

/** Tema ativo (esquema claro/escuro e paleta), para componentes que desenham fora do CSS: diagramas e gráficos. */
export const useActiveTheme = () => findTheme(useSettingsStore((s) => s.themeId));
