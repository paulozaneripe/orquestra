import { IconKey, IconPlugConnected, IconRosetteDiscountCheck } from '@tabler/icons-react';
import gitlabLogo from 'simple-icons/icons/gitlab.svg?raw';

import type { IntegrationKind } from '../../core/types';
import { BRAND_ACCENT } from '../../theme/themes';
import { CircleIcon } from './CircleIcon';
import { VectorGlyph } from './VectorGlyph';
import { YouTrackLogo } from './YouTrackLogo';

/** Tamanho único (com o fundo) dos ícones dos cartões de provedores, MCP e Git. */
export const CARD_ICON_SIZE = 32;
export const CARD_GLYPH_SIZE = 18;

/** Fonte única dos ícones das integrações (passo a passo e configurações). */
export function IntegrationIcon({ kind }: { kind: IntegrationKind }) {
  if (kind === 'youtrack') return <YouTrackLogo size={CARD_ICON_SIZE} />;
  return (
    <CircleIcon size={CARD_ICON_SIZE} background="#FC6D26" label="GitLab">
      <VectorGlyph svg={gitlabLogo} size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}

export function CustomMcpIcon() {
  return (
    <CircleIcon size={CARD_ICON_SIZE} background="#3F3F46">
      <IconPlugConnected size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}

export function SshKeyIcon() {
  return (
    <CircleIcon size={CARD_ICON_SIZE} background={BRAND_ACCENT}>
      <IconKey size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}

export function GpgIcon() {
  return (
    <CircleIcon size={CARD_ICON_SIZE} background="#1A7F37">
      <IconRosetteDiscountCheck size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}
