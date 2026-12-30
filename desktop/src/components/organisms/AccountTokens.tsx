import { ActionIcon, Avatar, Badge, Button, Group, Paper, PasswordInput, Stack, Text, TextInput, Tooltip } from '@mantine/core';
import { IconKey, IconPlus, IconTrash, IconArrowsExchange, IconPlugConnected, IconX, IconCheck } from '@tabler/icons-react';
import { useState } from 'react';
import { coreClient } from '../../core/coreClient';
import { useMessages } from '../../i18n';
import { useSetupStore } from '../../stores/useSetupStore';
import { errorMessage } from '../../utils/errors';
import { IntegrationIcon } from '../atoms/ServiceIcons';
import { INTEGRATION_LABEL } from '../../config/tools';
import type { CodeHost, ConnectionCheck } from '../../core/types';
import classes from './AccountTokens.module.css';

interface Props {
  setCheck: (check: ConnectionCheck | null) => void;
  kind: CodeHost;
  username?: string;
  baseUrl: string;
  change: () => void;
  test: () => Promise<void>;
  busy: boolean;
  remove?: { hint: string; confirm: () => Promise<void> };
}
export function AccountTokens({ kind, username, baseUrl, change, test, busy: defaultBusy, remove, setCheck }: Props) {
  const m = useMessages();
  const i = m.settings.integrations;
  const t = i.owners;
  const status = useSetupStore((s) => s.status);
  const github = kind === 'github';
  const accounts = username === undefined ? [] : [username.trim().replace(/^@+/, ''), ...(github ? (status?.githubOwners ?? []) : [])];

  const [disconnect, setDisconnect] = useState(false);
  const server = baseUrl.replace(/^https?:\/\//i, '').replace(/\/$/, '');
  const [editing, setEditing] = useState<'add' | 'replace' | 'remove' | null>(null);
  const [owner, setOwner] = useState('');
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const reset = (action: typeof editing = null, name = '') => {
    setEditing(action);
    setOwner(name);
    setToken('');
    setCheck(null);
  };
  const submit = async (action: NonNullable<typeof editing> | 'test', name: string) => {
    setBusy(true);
    try {
      const next = await coreClient.githubOwnerToken(name, action, action === 'add' || action === 'replace' ? token : undefined);
      useSetupStore.getState().apply(next);
      reset();
      if (action !== 'remove') setCheck({ ok: true, message: name + ' · ' + t.check });
    } catch (e) {
      setCheck({ ok: false, message: name + ' · ' + errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };
  const locked = busy || defaultBusy || !!editing || disconnect;
  const testId = 'integration-' + kind;
  return (
    <Stack gap="sm" data-testid={kind + '-owners'}>
      <Group justify="space-between" gap="xs">
        <Group gap="sm" wrap="nowrap" style={{ minWidth: 0 }}>
          <IntegrationIcon kind={kind} />
          <div style={{ minWidth: 0 }}>
            <Text fw={600} size="sm">
              {INTEGRATION_LABEL[kind]}
            </Text>
            <Text size="xs" c="dimmed" style={{ overflowWrap: 'anywhere' }}>
              {server || m.settings.connection.pending}
            </Text>
          </div>
        </Group>
        {(github || !accounts.length) && (
          <Button
            variant="outline"
            className={classes.add}
            size="xs"
            leftSection={<IconPlus size={15} />}
            disabled={locked}
            onClick={() => (accounts.length ? reset('add') : change())}
          >
            {t.add}
          </Button>
        )}
      </Group>
      <Group gap={6}>
        <IconKey size={15} />
        <Text fw={600} size="sm">
          {t.title}
        </Text>
        <Badge size="sm" variant="light" data-testid={testId + '-count'}>
          {accounts.length}
        </Badge>
      </Group>
      {!!accounts.length && (
        <div className={classes.grid}>
          {accounts.map((name, index) => {
            const primary = index === 0;
            const allowRemove = !primary || (!!remove && accounts.length === 1);
            const id = primary ? testId : testId + '-owner-' + name;
            const label = i.remove + ' · ' + name;
            return (
              <Paper key={id} p="sm" radius="md" withBorder bg="var(--o-surface)" className={classes.tile}>
                <Group justify="space-between" gap={6}>
                  <Group gap={8} wrap="nowrap" style={{ minWidth: 0 }}>
                    <Avatar size={30} radius={primary ? 'xl' : 'sm'} color={primary ? undefined : 'teal'}>
                      {name.slice(0, 1).toUpperCase()}
                    </Avatar>
                    <div style={{ minWidth: 0 }}>
                      <Text size="sm" fw={600} style={{ overflowWrap: 'anywhere' }}>
                        {primary ? '@' : ''}
                        {name}
                      </Text>
                      <Text size="xs" c="dimmed" style={{ overflowWrap: 'anywhere' }}>
                        {primary ? t.personal : name + '/*'}
                      </Text>
                    </div>
                  </Group>
                  <Badge variant="light" size="sm" color={primary ? 'green' : undefined} tt="none">
                    {primary ? t.default : t.scoped}
                  </Badge>
                </Group>
                <Group gap={6} mt="auto">
                  <Button
                    size="xs"
                    variant="outline"
                    className={classes.test}
                    leftSection={<IconPlugConnected size={15} />}
                    disabled={locked}
                    data-testid={id + '-test'}
                    onClick={() => (primary ? void test() : void submit('test', name))}
                  >
                    {t.test}
                  </Button>
                  <Button
                    size="xs"
                    variant="outline"
                    className={classes.swap}
                    leftSection={<IconArrowsExchange size={15} />}
                    disabled={locked}
                    data-testid={id + '-change'}
                    onClick={() => (primary ? change() : reset('replace', name))}
                  >
                    {t.replace}
                  </Button>
                  {allowRemove && (
                    <Tooltip label={label}>
                      <ActionIcon
                        size={30}
                        variant="outline"
                        color="red"
                        className={classes.trash}
                        aria-label={label}
                        ml="auto"
                        disabled={locked}
                        data-testid={id + '-remove'}
                        onClick={() => (primary ? setDisconnect(true) : reset('remove', name))}
                      >
                        <IconTrash size={16} />
                      </ActionIcon>
                    </Tooltip>
                  )}
                </Group>
              </Paper>
            );
          })}
        </div>
      )}
      {disconnect && remove && (
        <Stack gap="xs">
          <Text size="xs">{remove.hint}</Text>
          <Group gap="xs">
            <Button
              variant="outline"
              className={classes.trash}
              leftSection={<IconTrash size={14} />}
              size="xs"
              loading={defaultBusy}
              onClick={async () => {
                await remove.confirm();
                setDisconnect(false);
              }}
            >
              {i.confirmRemove}
            </Button>
            <Button variant="default" size="xs" disabled={defaultBusy} onClick={() => setDisconnect(false)}>
              {m.common.actions.cancel}
            </Button>
          </Group>
        </Stack>
      )}
      {editing && (
        <Paper p="sm" radius="md" withBorder>
          <Stack
            gap="xs"
            component="form"
            onSubmit={(e) => {
              e.preventDefault();
              if (!busy) void submit(editing, owner.trim());
            }}
          >
            {editing === 'remove' ? (
              <Text size="sm">
                <b>{owner}</b> · {t.confirm}
              </Text>
            ) : (
              <>
                <TextInput
                  size="xs"
                  label={t.owner}
                  placeholder="Acme-Labs"
                  value={owner}
                  disabled={busy || editing === 'replace'}
                  onChange={(e) => setOwner(e.currentTarget.value)}
                  required
                  autoComplete="off"
                />
                <PasswordInput
                  size="xs"
                  label="Personal access token"
                  value={token}
                  disabled={busy}
                  onChange={(e) => setToken(e.currentTarget.value)}
                  autoComplete="new-password"
                  required
                />
                <Text size="xs" c="dimmed">
                  {t.help} {t.hint}
                </Text>
              </>
            )}
            <Group gap="xs">
              <Button
                type="submit"
                size="xs"
                loading={busy}
                variant="outline"
                className={editing === 'remove' ? classes.trash : classes.add}
                leftSection={editing === 'remove' ? <IconTrash size={14} /> : <IconCheck size={14} />}
              >
                {editing === 'remove' ? i.confirmRemove : i.validateAndSave}
              </Button>
              <Button variant="default" leftSection={<IconX size={14} />} size="xs" disabled={busy} onClick={() => reset()}>
                {m.common.actions.cancel}
              </Button>
            </Group>
          </Stack>
        </Paper>
      )}
    </Stack>
  );
}
