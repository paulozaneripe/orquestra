import { IconBrandGithubFilled, IconFileText, IconKey, IconPlugConnected, IconRosetteDiscountCheck } from '@tabler/icons-react';
import githubLogo from 'simple-icons/icons/github.svg?raw';
import gitlabLogo from 'simple-icons/icons/gitlab.svg?raw';

import type { CodeHost, IntegrationKind } from '../../core/types';
import { BRAND_ACCENT } from '../../theme/themes';
import { useActiveTheme } from '../../theme/useActiveTheme';
import { CircleIcon } from './CircleIcon';
import { VectorGlyph } from './VectorGlyph';
import { YouTrackLogo } from './YouTrackLogo';

/** Tamanho único (com o fundo) dos ícones dos cartões de provedores, MCP e Git. */
export const CARD_ICON_SIZE = 32;
export const CARD_GLYPH_SIZE = 18;

/** Fonte única dos ícones das integrações (passo a passo e configurações). */
export function IntegrationIcon({ kind }: { kind: IntegrationKind }) {
  if (kind === 'youtrack') return <YouTrackLogo size={CARD_ICON_SIZE} />;
  if (kind === 'github') return <GithubIcon />;
  return (
    <CircleIcon size={CARD_ICON_SIZE} background="#FC6D26" label="GitLab">
      <VectorGlyph svg={gitlabLogo} size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}

/** Gato do GitHub (o Octocat preenchido, sem o círculo do logo) maior que os outros glifos, para ser o destaque. */
const GITHUB_CAT_SIZE = 22;

/** Cores do GitHub (#24292F e branco) invertidas pelo tema: círculo branco no escuro, escuro no claro; o gato no centro. */
function GithubIcon() {
  const isDark = useActiveTheme().scheme === 'dark';
  return (
    <CircleIcon size={CARD_ICON_SIZE} background={isDark ? '#FFFFFF' : GITHUB_DARK} color={isDark ? GITHUB_DARK : '#FFFFFF'} label="GitHub">
      <IconBrandGithubFilled size={GITHUB_CAT_SIZE} />
    </CircleIcon>
  );
}

const GITHUB_DARK = '#24292F';

const CODE_HOST_GLYPH: Record<CodeHost, { svg: string; label: string; color: string }> = {
  gitlab: { svg: gitlabLogo, label: 'GitLab', color: '#FC6D26' },
  // Na cor do texto em volta: legível no cartão, na lista e no tooltip (que tem o fundo invertido).
  github: { svg: githubLogo, label: 'GitHub', color: 'currentColor' },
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

/** Servidor MCP personalizado: a inicial do nome sobre a cor dele (`mcpServerColor`). */
export function McpServerIcon({ name, color, size = CARD_ICON_SIZE }: { name: string; color: string; size?: number }) {
  const initial = /[\p{L}\p{N}]/u.exec(name)?.[0]?.toUpperCase() ?? '?';
  return (
    <CircleIcon size={size} background={color} label={name}>
      <span style={{ fontSize: Math.round(size * 0.46), fontWeight: 700, lineHeight: 1 }}>{initial}</span>
    </CircleIcon>
  );
}

export function CustomMcpIcon({ size = CARD_ICON_SIZE }: { size?: number }) {
  return (
    <CircleIcon size={size} background="#3F3F46">
      <IconPlugConnected size={Math.round(size * (CARD_GLYPH_SIZE / CARD_ICON_SIZE))} />
    </CircleIcon>
  );
}

/** O AGENTS.md global: o documento no azul do destaque padrão, fixo para não mudar de cor com o tema. */
export function AgentsMdIcon() {
  return (
    <CircleIcon size={CARD_ICON_SIZE} background={BRAND_ACCENT}>
      <IconFileText size={CARD_GLYPH_SIZE} />
    </CircleIcon>
  );
}

/** Ícones da chave SSH e da assinatura GPG dentro de um campo (o `leftSection` dos selects da etapa do Git): só o desenho, colorido. */
const FIELD_GLYPH_SIZE = 16;

export function SshKeyIcon() {
  return <IconKey size={FIELD_GLYPH_SIZE} color="var(--mantine-color-blue-5)" />;
}

export function GpgIcon() {
  return <IconRosetteDiscountCheck size={FIELD_GLYPH_SIZE} color="var(--mantine-color-green-6)" />;
}
