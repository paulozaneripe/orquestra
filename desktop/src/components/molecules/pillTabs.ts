import classes from './PillTabs.module.css';

/** Props de `Tabs` para a barra em pílula: fonte única do estilo das abas internas (Provedores, editor de AGENTS.md). */
export const PILL_TABS_PROPS = {
  variant: 'pills',
  radius: 'xl',
  classNames: { list: classes.list, tab: classes.tab },
} as const;
