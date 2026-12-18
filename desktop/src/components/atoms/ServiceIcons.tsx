import { IconKey, IconPlugConnected, IconRosetteDiscountCheck } from '@tabler/icons-react';
import githubLogo from 'simple-icons/icons/github.svg?raw';
import gitlabLogo from 'simple-icons/icons/gitlab.svg?raw';

import type { CodeHost, IntegrationKind } from '../../core/types';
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
  if (kind === 'github')
    return (
      <CircleIcon size={CARD_ICON_SIZE} background="#24292F" label="GitHub">
        <VectorGlyph svg={githubLogo} size={CARD_GLYPH_SIZE} />
      </CircleIcon>
    );
  return (
    <CircleIcon size={CARD_ICON_SIZE} background="#FC6D26" label="GitLab">
      <VectorGlyph svg={gitlabLogo} size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}

const CODE_HOST_GLYPH: Record<CodeHost, { svg: string; label: string; color: string }> = {
  gitlab: { svg: gitlabLogo, label: 'GitLab', color: '#FC6D26' },
  github: { svg: githubLogo, label: 'GitHub', color: 'var(--mantine-color-text)' },
};

/** Logo pequeno do host de código, sem o fundo, para listas e rótulos. */
export function CodeHostGlyph({ kind, size = 14 }: { kind: CodeHost; size?: number }) {
  const glyph = CODE_HOST_GLYPH[kind];
  return (
    <span role="img" aria-label={glyph.label} style={{ display: 'inline-flex', color: glyph.color, flexShrink: 0 }}>
      <VectorGlyph svg={glyph.svg} size={size} />
    </span>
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
