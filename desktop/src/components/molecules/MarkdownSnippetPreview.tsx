import { Button, Group, Text } from '@mantine/core';
import { IconPencil } from '@tabler/icons-react';
import type { CSSProperties } from 'react';

import { intlLocale, useMessages } from '../../i18n';
import { countCharacters } from '../../utils/text';
import classes from './MarkdownSnippetPreview.module.css';

/** Linhas mostradas no cartão por padrão; o texto completo é editado na janela grande. */
const DEFAULT_PREVIEW_LINES = 6;

interface MarkdownSnippetPreviewProps {
  value: string;
  maxChars: number;
  onEdit: () => void;
  testId: string;
  /** Texto quando ainda não há conteúdo. */
  emptyText: string;
  /** Linhas do começo do texto mostradas no cartão. */
  previewLines?: number;
}

/** Começo de um texto Markdown longo (AGENTS.md, descrição do MR), o tamanho e o botão que abre o editor grande. */
export function MarkdownSnippetPreview({
  value,
  maxChars,
  onEdit,
  testId,
  emptyText,
  previewLines = DEFAULT_PREVIEW_LINES,
}: MarkdownSnippetPreviewProps) {
  const m = useMessages();
  const lines = value.split('\n');
  const isTruncated = lines.length > previewLines;
  return (
    <>
      {value.trim() ? (
        <div
          className={classes.snippet}
          style={{ '--preview-lines': previewLines } as CSSProperties}
          data-truncated={isTruncated || undefined}
          data-testid={`${testId}-preview`}
        >
          {lines.slice(0, previewLines).join('\n')}
        </div>
      ) : (
        <div className={classes.empty}>{emptyText}</div>
      )}
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {m.richContent.snippet.characters(countCharacters(value).toLocaleString(intlLocale()), maxChars.toLocaleString(intlLocale()))}
        </Text>
        <Button size="xs" variant="light" leftSection={<IconPencil size={14} />} onClick={onEdit} data-testid={`${testId}-open`}>
          {value.trim() ? m.common.actions.edit : m.richContent.snippet.write}
        </Button>
      </Group>
    </>
  );
}
