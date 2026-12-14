import { Button, FileButton, Group, Modal, Tabs, Text, Textarea } from '@mantine/core';
import { IconDeviceFloppy, IconEye, IconFileImport, IconPencil } from '@tabler/icons-react';
import { useState } from 'react';

import { useSubmission } from '../../hooks/useSubmission';
import { intlLocale, useMessages } from '../../i18n';
import { errorMessage } from '../../utils/errors';
import { countCharacters } from '../../utils/text';
import { ErrorAlert } from '../molecules/ErrorAlert';
import { MarkdownContent } from '../molecules/MarkdownContent';
import { PILL_TABS_PROPS } from '../molecules/pillTabs';
import classes from './MarkdownEditorDialog.module.css';

type EditorMode = 'edit' | 'preview';

const formatCount = (n: number) => n.toLocaleString(intlLocale());

interface MarkdownEditorDialogProps {
  title: string;
  initialValue: string;
  maxChars: number;
  placeholder: string;
  /** Nome do campo para leitores de tela. */
  ariaLabel: string;
  /** Prefixo dos data-testid (modal, abas e salvar). */
  testId: string;
  onSave: (content: string) => Promise<void>;
  onClose: () => void;
}

/**
 * Editor grande de Markdown (90% da janela) com Editar/Visualizar, importação de arquivo e contador. Montado só enquanto
 * aberto: o rascunho nasce do texto gravado e some ao fechar.
 */
export function MarkdownEditorDialog({
  title,
  initialValue,
  maxChars,
  placeholder,
  ariaLabel,
  testId,
  onSave,
  onClose,
}: MarkdownEditorDialogProps) {
  const [draft, setDraft] = useState(initialValue);
  const [mode, setMode] = useState<EditorMode>('edit');
  const [importError, setImportError] = useState<string | null>(null);
  const [isConfirmingDiscard, setIsConfirmingDiscard] = useState(false);
  const { isSaving, error, run } = useSubmission(onClose);
  const m = useMessages();
  const t = m.settings.markdownEditor;

  const length = countCharacters(draft);
  const isOverLimit = length > maxChars;
  const isDirty = draft !== initialValue;

  // Esc, X ou Descartar: sem alterações fecha direto; com alterações, pede confirmação no rodapé.
  const requestClose = () => (isDirty ? setIsConfirmingDiscard(true) : onClose());

  const importFile = async (file: File | null) => {
    if (!file) return;
    setImportError(null);
    try {
      setDraft(await file.text());
      setMode('edit');
    } catch (cause) {
      setImportError(t.readFailed(file.name, errorMessage(cause)));
    }
  };

  return (
    <Modal
      opened
      onClose={requestClose}
      title={title}
      size="90%"
      radius="lg"
      centered
      classNames={{ content: classes.content, header: classes.header, body: classes.body }}
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
    >
      <div className={classes.toolbar} data-testid={`${testId}-modal`}>
        <span />
        <Tabs value={mode} onChange={(next) => next && setMode(next as EditorMode)} {...PILL_TABS_PROPS}>
          <Tabs.List>
            <Tabs.Tab value="edit" leftSection={<IconPencil size={15} />} data-testid={`${testId}-mode-edit`}>
              {m.common.actions.edit}
            </Tabs.Tab>
            <Tabs.Tab value="preview" leftSection={<IconEye size={15} />} data-testid={`${testId}-mode-preview`}>
              {t.preview}
            </Tabs.Tab>
          </Tabs.List>
        </Tabs>
        <FileButton onChange={importFile} accept=".md,.markdown,.txt,text/markdown,text/plain">
          {(props) => (
            <Button {...props} variant="subtle" size="xs" leftSection={<IconFileImport size={15} />}>
              {t.importFile}
            </Button>
          )}
        </FileButton>
      </div>

      {mode === 'edit' ? (
        <Textarea
          classNames={{ root: classes.editorRoot, wrapper: classes.editorWrapper, input: classes.editorInput }}
          placeholder={placeholder}
          value={draft}
          onChange={(event) => setDraft(event.currentTarget.value)}
          error={isOverLimit}
          aria-label={ariaLabel}
          data-autofocus
        />
      ) : (
        <div className={classes.preview}>
          {draft.trim() ? (
            <MarkdownContent content={draft} />
          ) : (
            <Text size="sm" c="dimmed">
              {t.nothingToPreview}
            </Text>
          )}
        </div>
      )}

      <ErrorAlert error={importError ?? error} />

      <div className={classes.footer}>
        <Text size="xs" c={isOverLimit ? 'red' : 'dimmed'}>
          {t.charCount(formatCount(length), formatCount(maxChars))}
          {isOverLimit && t.overLimit}
        </Text>
        {isConfirmingDiscard ? (
          <Group gap="xs">
            <Text size="sm">{t.confirmDiscard}</Text>
            <Button variant="default" size="xs" onClick={() => setIsConfirmingDiscard(false)}>
              {t.keepEditing}
            </Button>
            <Button color="red" size="xs" onClick={onClose}>
              {t.discardAndClose}
            </Button>
          </Group>
        ) : (
          <Group gap="xs">
            <Button variant="default" size="xs" onClick={requestClose}>
              {isDirty ? t.discard : m.common.actions.close}
            </Button>
            <Button
              size="xs"
              leftSection={<IconDeviceFloppy size={15} />}
              disabled={!isDirty || isOverLimit}
              loading={isSaving}
              onClick={() => run(() => onSave(draft))}
              data-testid={`${testId}-save`}
            >
              {m.common.actions.save}
            </Button>
          </Group>
        )}
      </div>
    </Modal>
  );
}
