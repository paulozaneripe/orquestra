import type { MantineColor } from '@mantine/core';

import type { FileChangeKind } from '../core/types';
import { messages } from '../i18n';

/** Com a aba Alterações aberta e agentes trabalhando, o diff é lido de novo neste intervalo. */
export const CHANGES_POLL_MS = 5_000;

const FILE_CHANGE_BADGE_COLOR: Partial<Record<FileChangeKind, MantineColor>> = {
  added: 'green',
  deleted: 'red',
  renamed: 'gray',
};

/** Selo do tipo da mudança no cabeçalho do arquivo; a alteração comum não tem selo. */
export function fileChangeBadge(kind: FileChangeKind): { label: string; color: MantineColor } | undefined {
  const color = FILE_CHANGE_BADGE_COLOR[kind];
  const labels: Partial<Record<FileChangeKind, string>> = messages().panels.changes.kindBadges;
  return color && { label: labels[kind] ?? kind, color };
}

export const UNCOMMITTED_BADGE_COLOR: MantineColor = 'yellow';
