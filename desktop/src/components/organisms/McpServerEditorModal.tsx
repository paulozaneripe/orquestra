import {
  ActionIcon,
  Button,
  Collapse,
  Group,
  Modal,
  PasswordInput,
  SegmentedControl,
  Stack,
  Text,
  Textarea,
  TextInput,
  Tooltip,
} from '@mantine/core';
import { IconChevronDown, IconChevronUp, IconPlus, IconTrash, IconX } from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import { coreClient } from '../../core/coreClient';
import type { McpServerDraft, McpServerView, McpTransportDraft } from '../../core/types';
import { useSubmission } from '../../hooks/useSubmission';
import { useMessages } from '../../i18n';
import { useMcpServerStore } from '../../stores/useMcpServerStore';
import { useUiStore } from '../../stores/useUiStore';
import { errorMessage } from '../../utils/errors';
import { ErrorAlert } from '../molecules/ErrorAlert';
import { deleteButtonProps } from '../molecules/deleteButton';

type TransportKind = McpTransportDraft['type'];

/** Linha de variável ou cabeçalho; `stored` = o valor já está no cofre e o campo vazio o mantém. */
interface EntryRow {
  key: number;
  name: string;
  value: string;
  stored: boolean;
}

interface FormState {
  name: string;
  kind: TransportKind;
  command: string;
  /** Um argumento por linha. */
  args: string;
  env: EntryRow[];
  url: string;
  headers: EntryRow[];
}

let nextRowKey = 0;
const row = (name = '', value = '', stored = false): EntryRow => ({ key: nextRowKey++, name, value, stored });

/** Estado inicial: vazio no cadastro; na edição, os nomes guardados com os valores mantidos no cofre. */
function initialState(server: McpServerView | null): FormState {
  const empty: FormState = { name: '', kind: 'stdio', command: '', args: '', env: [], url: '', headers: [] };
  if (!server) return empty;
  const { transport } = server;
  if (transport.type === 'stdio')
    return {
      ...empty,
      name: server.name,
      command: transport.command,
      args: transport.args.join('\n'),
      env: transport.env.map((name) => row(name, '', true)),
    };
  return { ...empty, name: server.name, kind: 'http', url: transport.url, headers: transport.headers.map((name) => row(name, '', true)) };
}

/** O cadastro lido do JSON colado vira o formulário (valores novos, nada guardado ainda). */
function stateFromDraft(draft: McpServerDraft): FormState {
  const { transport } = draft;
  const entries = (list: { name: string; value: string | null }[]) => list.map((e) => row(e.name, e.value ?? ''));
  if (transport.type === 'stdio')
    return {
      ...initialState(null),
      name: draft.name,
      command: transport.command,
      args: transport.args.join('\n'),
      env: entries(transport.env),
    };
  return { ...initialState(null), name: draft.name, kind: 'http', url: transport.url, headers: entries(transport.headers) };
}

/** Linhas preenchidas; um nome sem valor só vale se o valor já estiver no cofre. */
function filledEntries(rows: EntryRow[]) {
  return rows.filter((r) => r.name.trim() !== '' || r.value !== '');
}

function areEntriesComplete(rows: EntryRow[]): boolean {
  return filledEntries(rows).every((r) => r.name.trim() !== '' && (r.value !== '' || r.stored));
}

function toDraft(state: FormState, id: string | undefined): McpServerDraft {
  const entries = (rows: EntryRow[]) =>
    filledEntries(rows).map((r) => ({ name: r.name.trim(), value: r.value === '' && r.stored ? null : r.value }));
  const transport: McpTransportDraft =
    state.kind === 'stdio'
      ? { type: 'stdio', command: state.command.trim(), args: state.args.split('\n').map((a) => a.trim()), env: entries(state.env) }
      : { type: 'http', url: state.url.trim(), headers: entries(state.headers) };
  return { id, name: state.name.trim(), transport };
}

interface EntryRowsProps {
  label: string;
  addLabel: string;
  rows: EntryRow[];
  onChange: (rows: EntryRow[]) => void;
  testId: string;
}

/** Variáveis de ambiente ou cabeçalhos: nome à esquerda, valor secreto à direita. */
function EntryRows({ label, addLabel, rows, onChange, testId }: EntryRowsProps) {
  const t = useMessages().settings.mcp.form;
  const update = (key: number, change: Partial<EntryRow>) => onChange(rows.map((r) => (r.key === key ? { ...r, ...change } : r)));
  return (
    <Stack gap={6} data-testid={testId}>
      <Text size="sm" fw={500}>
        {label}
      </Text>
      {rows.map((r) => (
        <Group key={r.key} gap="xs" wrap="nowrap" align="flex-start">
          <TextInput
            placeholder={t.entryName}
            aria-label={t.entryName}
            value={r.name}
            // Outro nome não tem valor guardado.
            onChange={(e) => update(r.key, { name: e.currentTarget.value, stored: false })}
            style={{ flex: 1 }}
          />
          <PasswordInput
            placeholder={r.stored ? t.storedValue : t.entryValue}
            aria-label={t.entryValue}
            value={r.value}
            onChange={(e) => update(r.key, { value: e.currentTarget.value })}
            style={{ flex: 1.4 }}
          />
          <Tooltip label={t.removeEntry}>
            <ActionIcon
              variant="subtle"
              color="gray"
              size={36}
              onClick={() => onChange(rows.filter((other) => other.key !== r.key))}
              aria-label={t.removeEntry}
            >
              <IconX size={14} />
            </ActionIcon>
          </Tooltip>
        </Group>
      ))}
      <Group>
        <Button size="compact-xs" variant="subtle" leftSection={<IconPlus size={12} />} onClick={() => onChange([...rows, row()])}>
          {addLabel}
        </Button>
      </Group>
    </Stack>
  );
}

interface ImportSectionProps {
  onSingle: (draft: McpServerDraft) => void;
  /** Cadastra todos de uma vez; devolve os que falharam. */
  onAddAll: (drafts: McpServerDraft[]) => Promise<string[]>;
}

/** Bloco `mcpServers` colado: um servidor preenche o formulário; vários podem entrar de uma vez. */
function ImportSection({ onSingle, onAddAll }: ImportSectionProps) {
  const t = useMessages().settings.mcp.form;
  const [expanded, setExpanded] = useState(false);
  const [text, setText] = useState('');
  const [drafts, setDrafts] = useState<McpServerDraft[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [failures, setFailures] = useState<string[]>([]);
  const [isBusy, setIsBusy] = useState(false);

  const read = async () => {
    setIsBusy(true);
    setError(null);
    setFailures([]);
    try {
      const found = await coreClient.parseMcpServers(text);
      if (found.length === 1) {
        onSingle(found[0]);
        setDrafts([]);
        setExpanded(false);
      } else setDrafts(found);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setIsBusy(false);
    }
  };

  const addAll = async () => {
    setIsBusy(true);
    try {
      setFailures(await onAddAll(drafts));
    } finally {
      setIsBusy(false);
    }
  };

  return (
    <Stack gap={6}>
      <Group>
        <Button
          variant="subtle"
          size="compact-xs"
          color="gray"
          rightSection={expanded ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />}
          onClick={() => setExpanded((e) => !e)}
          aria-expanded={expanded}
          data-testid="mcp-import-toggle"
        >
          {t.importToggle}
        </Button>
      </Group>
      <Collapse in={expanded}>
        <Stack gap="xs">
          <Textarea
            label={t.importLabel}
            value={text}
            onChange={(e) => setText(e.currentTarget.value)}
            autosize
            minRows={4}
            maxRows={10}
            styles={{ input: { fontFamily: 'var(--mantine-font-family-monospace)', fontSize: 12 } }}
            data-testid="mcp-import-text"
          />
          <Group gap="xs">
            <Button
              size="xs"
              variant="light"
              disabled={text.trim() === ''}
              loading={isBusy && drafts.length === 0}
              onClick={() => void read()}
            >
              {t.importRead}
            </Button>
            {drafts.length > 1 && (
              <Button size="xs" loading={isBusy} onClick={() => void addAll()} data-testid="mcp-import-add-all">
                {t.importAddAll(drafts.length)}
              </Button>
            )}
          </Group>
          {drafts.length > 1 && (
            <Text size="xs" c="dimmed">
              {t.importFound(drafts.length, drafts.map((d) => d.name).join(', '))}
            </Text>
          )}
          <ErrorAlert error={error ?? (failures.length > 0 ? failures.join('\n') : null)} />
        </Stack>
      </Collapse>
    </Stack>
  );
}

function McpServerForm({ editing, onDone }: { editing: McpServerView | null; onDone: () => void }) {
  const m = useMessages();
  const t = m.settings.mcp.form;
  const { save, remove } = useMcpServerStore.getState();
  const [state, setState] = useState<FormState>(() => initialState(editing));
  const [isConfirmingRemove, setIsConfirmingRemove] = useState(false);
  const { isSaving, error, run } = useSubmission(onDone);
  const set = (change: Partial<FormState>) => setState((s) => ({ ...s, ...change }));

  const hasTarget = state.kind === 'stdio' ? state.command.trim() !== '' : state.url.trim() !== '';
  const entries = state.kind === 'stdio' ? state.env : state.headers;
  const canSubmit = state.name.trim() !== '' && hasTarget && areEntriesComplete(entries);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit) return;
    void run(async () => void (await save(toDraft(state, editing?.id))));
  };

  const addAll = async (drafts: McpServerDraft[]) => {
    const failures: string[] = [];
    for (const draft of drafts) await save(draft).catch((e) => failures.push(t.importFailed(draft.name, errorMessage(e))));
    if (failures.length === 0) onDone();
    return failures;
  };

  return (
    <Stack component="form" gap="sm" onSubmit={submit} data-testid="mcp-server-editor">
      {!editing && <ImportSection onSingle={(draft) => setState(stateFromDraft(draft))} onAddAll={addAll} />}
      <TextInput
        label={t.name}
        placeholder={t.namePlaceholder}
        value={state.name}
        onChange={(e) => set({ name: e.currentTarget.value })}
        maxLength={40}
        required
        data-testid="mcp-server-name"
      />
      <SegmentedControl
        value={state.kind}
        onChange={(value) => set({ kind: value as TransportKind })}
        data={[
          { value: 'stdio', label: t.transport.stdio },
          { value: 'http', label: t.transport.http },
        ]}
        data-testid="mcp-server-transport"
      />
      {state.kind === 'stdio' ? (
        <>
          <TextInput
            label={t.command}
            description={t.commandHint}
            placeholder={t.commandPlaceholder}
            value={state.command}
            onChange={(e) => set({ command: e.currentTarget.value })}
            required
            data-testid="mcp-server-command"
          />
          <Textarea
            label={t.args}
            description={t.argsHint}
            placeholder={t.argsPlaceholder}
            value={state.args}
            onChange={(e) => set({ args: e.currentTarget.value })}
            autosize
            minRows={2}
            maxRows={8}
            styles={{ input: { fontFamily: 'var(--mantine-font-family-monospace)', fontSize: 12 } }}
            data-testid="mcp-server-args"
          />
          <EntryRows label={t.env} addLabel={t.addEnv} rows={state.env} onChange={(env) => set({ env })} testId="mcp-server-env" />
        </>
      ) : (
        <>
          <TextInput
            label={t.url}
            placeholder={t.urlPlaceholder}
            value={state.url}
            onChange={(e) => set({ url: e.currentTarget.value })}
            required
            data-testid="mcp-server-url"
          />
          <EntryRows
            label={t.headers}
            addLabel={t.addHeader}
            rows={state.headers}
            onChange={(headers) => set({ headers })}
            testId="mcp-server-headers"
          />
        </>
      )}
      <Text size="xs" c="dimmed">
        {t.secretsHint}
      </Text>

      <ErrorAlert error={error} />

      <Group justify="space-between">
        {editing ? (
          <Tooltip label={t.removeHint} disabled={!isConfirmingRemove}>
            <Button
              {...deleteButtonProps(isConfirmingRemove)}
              leftSection={<IconTrash size={16} />}
              loading={isSaving && isConfirmingRemove}
              onClick={() => (isConfirmingRemove ? void run(() => remove(editing.id)) : setIsConfirmingRemove(true))}
              data-testid="mcp-server-remove"
            >
              {isConfirmingRemove ? t.confirmRemove : t.removeServer}
            </Button>
          </Tooltip>
        ) : (
          <span />
        )}
        <Group gap="xs">
          <Button variant="default" onClick={onDone} disabled={isSaving}>
            {m.common.actions.cancel}
          </Button>
          <Button type="submit" loading={isSaving && !isConfirmingRemove} disabled={!canSubmit} data-testid="mcp-server-submit">
            {editing ? t.save : t.create}
          </Button>
        </Group>
      </Group>
    </Stack>
  );
}

/** Cadastro e edição de servidores MCP personalizados, aberto por cima das configurações. */
export function McpServerEditorModal() {
  const t = useMessages().settings.mcp.form;
  const target = useUiStore((s) => s.mcpServerEditor);
  const closeEditor = useUiStore((s) => s.closeMcpServerEditor);
  const servers = useMcpServerStore((s) => s.servers);
  const editing = target?.mode === 'edit' ? (servers?.find((s) => s.id === target.serverId) ?? null) : null;
  // Se o servidor em edição sumir (ex.: removido), fecha o editor.
  useEffect(() => {
    if (target?.mode === 'edit' && !editing) closeEditor();
  }, [target, editing, closeEditor]);

  return (
    <Modal
      opened={target !== null}
      onClose={closeEditor}
      title={editing ? t.editTitle(editing.name) : t.createTitle}
      size={620}
      radius="lg"
      centered
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
    >
      {target && <McpServerForm key={editing?.id ?? 'new'} editing={editing} onDone={closeEditor} />}
    </Modal>
  );
}
