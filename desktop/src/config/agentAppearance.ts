import {
  IconBolt,
  IconBook,
  IconBrush,
  IconBug,
  IconBulb,
  IconCalendar,
  IconChartBar,
  IconCheck,
  IconCloud,
  IconCode,
  IconDatabase,
  IconFileText,
  IconGitMerge,
  IconLanguage,
  IconListCheck,
  IconLock,
  IconMessage,
  IconPencil,
  IconRocket,
  IconSearch,
  IconShieldCheck,
  IconTerminal2,
  IconTestPipe,
  IconUsers,
  type Icon,
} from '@tabler/icons-react';

import type { AgentAppearance } from '../core/types';
import { messages, type Messages } from '../i18n';

type AgentGlyphKey = keyof Messages['runs']['agentAppearance']['glyphs'];
type AgentColorName = keyof Messages['runs']['agentAppearance']['colors'];

export interface AgentGlyph {
  /** Chave persistida nos agentes (contrato): não renomear, só trocar o rótulo ou o desenho. */
  key: string;
  label: string;
  icon: Icon;
}

/** Símbolo com o rótulo lido no idioma em uso a cada acesso (nunca no carregamento do módulo). */
const glyph = (key: AgentGlyphKey, icon: Icon): AgentGlyph => ({
  key,
  icon,
  get label() {
    return messages().runs.agentAppearance.glyphs[key];
  },
});

/** Fonte única dos símbolos do selo dos agentes. */
export const AGENT_GLYPHS: AgentGlyph[] = [
  glyph('message', IconMessage),
  glyph('check', IconCheck),
  glyph('code', IconCode),
  glyph('search', IconSearch),
  glyph('chart-bar', IconChartBar),
  glyph('test-pipe', IconTestPipe),
  glyph('bug', IconBug),
  glyph('terminal', IconTerminal2),
  glyph('git-merge', IconGitMerge),
  glyph('database', IconDatabase),
  glyph('shield-check', IconShieldCheck),
  glyph('lock', IconLock),
  glyph('list-check', IconListCheck),
  glyph('calendar', IconCalendar),
  glyph('file-text', IconFileText),
  glyph('book', IconBook),
  glyph('pencil', IconPencil),
  glyph('language', IconLanguage),
  glyph('brush', IconBrush),
  glyph('bulb', IconBulb),
  glyph('users', IconUsers),
  glyph('cloud', IconCloud),
  glyph('rocket', IconRocket),
  glyph('bolt', IconBolt),
];

export interface AgentColor {
  value: string;
  label: string;
}

/** Cor com o rótulo lido no idioma em uso a cada acesso (nunca no carregamento do módulo). */
const color = (value: string, name: AgentColorName): AgentColor => ({
  value,
  get label() {
    return messages().runs.agentAppearance.colors[name];
  },
});

/** Fonte única das cores de fundo do selo (todas com contraste para o símbolo branco). */
export const AGENT_COLORS: AgentColor[] = [
  color('#2F81F7', 'blue'),
  color('#0969DA', 'darkBlue'),
  color('#1B7C83', 'teal'),
  color('#1A7F37', 'green'),
  color('#BF8700', 'amber'),
  color('#FC6D26', 'orange'),
  color('#D97757', 'terracotta'),
  color('#CF222E', 'red'),
  color('#BF3989', 'magenta'),
  color('#8250DF', 'purple'),
  color('#3F3F46', 'graphite'),
  color('#6E7781', 'gray'),
];

/** Aparência inicial de um agente novo. */
export const DEFAULT_AGENT_APPEARANCE: AgentAppearance = { glyph: 'bolt', color: '#1B7C83' };

/** Símbolo desconhecido (ex.: removido do catálogo) cai no robô sem símbolo específico. */
export function findAgentGlyph(key: string): AgentGlyph | undefined {
  return AGENT_GLYPHS.find((glyph) => glyph.key === key);
}
