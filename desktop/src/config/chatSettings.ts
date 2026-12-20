import type { MantineColor } from '@mantine/core';

import type { Effort, EffortScaleLevel, PermissionMode } from '../core/types';
import { messages, type Messages } from '../i18n';

export const DEFAULT_EFFORT: Effort = 'medium';

/** Esforço de um chat livre novo, sem escolha da pessoa: ele começa num modelo pequeno e barato, e no esforço baixo. */
export const FREE_CHAT_DEFAULT_EFFORT: Effort = 'low';

/**
 * Nome dos níveis conhecidos no idioma em uso (`richContent.effortLevels`). Um nível novo de uma CLI funciona sem estar
 * lá: aparece com o nome dela (`effortLabel`) e com a explicação da CLI. Para dar um nome a ele, basta acrescentá-lo lá.
 */
const knownEffortLabel = (effort: Effort, m: Messages): string | undefined => m.richContent.effortLevels[effort];

/** `m`: passe o de `useMessages()` dentro de componentes, para redesenhar quando o idioma chega. */
export function effortLabel(effort: Effort, m: Messages = messages()): string {
  const known = knownEffortLabel(effort, m);
  if (known) return known;
  const words = effort.replace(/[-_]+/g, ' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** Explicação da CLI (em inglês) para os níveis sem nome no dicionário; os conhecidos dispensam. */
export function effortDescription(effort: Effort, scale: EffortScaleLevel[], m: Messages = messages()): string | null {
  if (knownEffortLabel(effort, m)) return null;
  return scale.find((level) => level.key === effort)?.description ?? null;
}

const scalePosition = (scale: EffortScaleLevel[], effort: Effort) => scale.findIndex((level) => level.key === effort);

/** Acima do padrão, do mais barato ao mais caro: quanto mais esforço, mais tokens (e mais caro), mais quente a cor. */
const WARMER_COLORS: MantineColor[] = ['yellow', 'orange', 'red', 'grape', 'pink'];

/**
 * Cor do nível pela posição na escala: até o padrão (médio) fica neutra; acima dele, esquenta um tom por nível, e os
 * níveis além do último tom ficam com ele. Um nível novo ganha cor sem estar em nenhuma tabela.
 */
export function effortColor(effort: Effort, scale: EffortScaleLevel[]): MantineColor | undefined {
  const position = scalePosition(scale, effort);
  const stepsAboveDefault = position - scalePosition(scale, DEFAULT_EFFORT);
  if (position < 0 || stepsAboveDefault <= 0) return undefined;
  return WARMER_COLORS[Math.min(stepsAboveDefault, WARMER_COLORS.length) - 1];
}

/** Cor de texto do nível (vazia = cor normal do texto). */
export const effortTextColor = (effort: Effort, scale: EffortScaleLevel[]) => {
  const color = effortColor(effort, scale);
  return color ? `var(--mantine-color-${color}-filled)` : undefined;
};

/**
 * Nível que o modelo vai usar de fato: o pedido, ou o aceito mais próximo na escala (no empate, o mais alto); um pedido
 * fora da escala conta como o padrão. Só para exibir; quem aplica é o núcleo (`EffortScale::closest_supported`), com a
 * mesma regra. Nulo = modelo sem esse controle.
 */
export function effectiveEffort(requested: Effort, supported: Effort[], scale: EffortScaleLevel[]): Effort | null {
  if (supported.includes(requested)) return requested;
  const position = (effort: Effort) => scalePosition(scale, effort);
  const target = position(requested) >= 0 ? position(requested) : position(DEFAULT_EFFORT);
  const ranked = supported.filter((level) => position(level) >= 0);
  if (target < 0 || ranked.length === 0) return supported[0] ?? null;
  const distance = (effort: Effort) => Math.abs(position(effort) - target);
  return ranked.reduce((best, level) => {
    const isCloser = distance(level) < distance(best) || (distance(level) === distance(best) && position(level) > position(best));
    return isCloser ? level : best;
  });
}

/** O mais alto que o LLM do Orquestrador pode usar: a escolha é uma chamada curta, e esforço alto só gasta mais. */
export const ROUTER_MAX_EFFORT: Effort = 'medium';

/** Os níveis do modelo que cabem no LLM do Orquestrador (até `ROUTER_MAX_EFFORT` na escala). */
export function routerEffortLevels(supported: Effort[], scale: EffortScaleLevel[]): Effort[] {
  const ceiling = scalePosition(scale, ROUTER_MAX_EFFORT);
  return supported.filter((level) => {
    const position = scalePosition(scale, level);
    return position >= 0 && position <= ceiling;
  });
}

/**
 * Cor do nível no LLM do Orquestrador: o teto (`ROUTER_MAX_EFFORT`) já fica vermelho, porque para uma escolha curta até
 * ele é demais; os outros seguem a cor de sempre.
 */
export const routerEffortTextColor = (effort: Effort, scale: EffortScaleLevel[]) =>
  effort === ROUTER_MAX_EFFORT ? 'var(--mantine-color-red-filled)' : effortTextColor(effort, scale);

export const DEFAULT_PERMISSION_MODE: PermissionMode = 'bypassPermissions';

interface PermissionModeOption {
  mode: PermissionMode;
  label: string;
  description: string;
  /** Texto quando a publicação no GitLab e no YouTrack não pede aprovação sempre (só onde muda). */
  descriptionWithoutPublishingApproval?: string;
}

/** Modos na ordem do menu (as chaves são contrato com o núcleo). */
const PERMISSION_MODE_ORDER: PermissionMode[] = ['ask', 'acceptEdits', 'plan', 'bypassPermissions'];

/** Modos com o nome e a explicação no idioma em uso (montar na hora de desenhar). */
export function permissionModeOptions(m: Messages = messages()): PermissionModeOption[] {
  const texts = m.richContent.permissionModes;
  return PERMISSION_MODE_ORDER.map((mode) => ({ mode, ...texts[mode] }));
}

/** O que o modo faz, conforme publicar peça ou não aprovação em qualquer modo neste chat (`useCurrentQueue`). */
export function permissionModeDescription(option: PermissionModeOption, asksBeforePublishing: boolean): string {
  if (!asksBeforePublishing && option.descriptionWithoutPublishingApproval) return option.descriptionWithoutPublishingApproval;
  return option.description;
}

export const permissionModeLabel = (mode: PermissionMode, m: Messages = messages()) => m.richContent.permissionModes[mode]?.label ?? mode;
