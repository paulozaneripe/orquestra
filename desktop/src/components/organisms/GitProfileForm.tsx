import { Alert, Button, Group, Loader, Paper, Select, Stack, Switch, Text, TextInput } from '@mantine/core';
import { IconAlertCircle, IconAlertTriangle, IconCircleCheck } from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import { CODE_HOSTS, INTEGRATION_LABEL } from '../../config/tools';
import { coreClient } from '../../core/coreClient';
import type { CodeHost, GitEnvironment, SshCheck, SshKeyInfo } from '../../core/types';
import { useSetupStore } from '../../stores/useSetupStore';
import { GpgIcon, IntegrationIcon, SshKeyIcon } from '../atoms/ServiceIcons';
import { ConnectionCheckAlert } from '../molecules/ConnectionCheckAlert';
import { errorMessage } from '../../utils/errors';
import { useMessages, type Messages } from '../../i18n';

interface GitProfileFormProps {
  submitLabel: string;
  onSaved?: () => void;
}

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

function sshKeyOption(key: SshKeyInfo, m: Messages) {
  const details = [key.keyType, key.comment].filter(Boolean).join(' · ');
  return {
    value: key.publicKeyPath,
    label: `${fileName(key.publicKeyPath)}${details ? ` (${details})` : ''}${key.hasPrivateKey ? '' : m.settings.git.noPrivateKey}`,
    disabled: !key.hasPrivateKey,
  };
}

type ByHost<T> = Partial<Record<CodeHost, T>>;

/**
 * Identidade git própria dos agentes: nome, e-mail, uma chave SSH por host de código conectado (obrigatória, testada nele)
 * e GPG (opcional).
 */
export function GitProfileForm({ submitLabel, onSaved }: GitProfileFormProps) {
  const profile = useSetupStore((s) => s.status?.git ?? null);
  const integrations = useSetupStore((s) => s.status?.integrations);
  const saveGitProfile = useSetupStore((s) => s.saveGitProfile);
  const connectedHosts = CODE_HOSTS.filter((kind) => integrations?.some((integration) => integration.kind === kind));

  const [environment, setEnvironment] = useState<GitEnvironment | null>(null);
  const [userName, setUserName] = useState(profile?.userName ?? '');
  const [userEmail, setUserEmail] = useState(profile?.userEmail ?? '');
  const [sshKeys, setSshKeys] = useState<ByHost<string>>(() =>
    Object.fromEntries((profile?.sshKeys ?? []).map((key) => [key.kind, key.publicKeyPath])),
  );
  const [useSigning, setUseSigning] = useState(Boolean(profile?.signing));
  const [signingKeyId, setSigningKeyId] = useState<string | null>(profile?.signing?.keyId ?? null);
  const [sshChecks, setSshChecks] = useState<ByHost<SshCheck>>({});
  const [testingHost, setTestingHost] = useState<CodeHost | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isSaved, setIsSaved] = useState(false);
  const m = useMessages();
  const t = m.settings.git;

  // Sugestões da máquina (~/.gitconfig e ~/.ssh) só preenchem o que ainda está vazio; o ~/.gitconfig nunca é alterado.
  useEffect(() => {
    void coreClient.detectGit().then((detected) => {
      setEnvironment(detected);
      setUserName((current) => current || detected.suggestedUserName || '');
      setUserEmail((current) => current || detected.suggestedUserEmail || '');
      const firstKey = detected.sshKeys.find((k) => k.hasPrivateKey)?.publicKeyPath;
      if (firstKey) setSshKeys((current) => Object.fromEntries(CODE_HOSTS.map((kind) => [kind, current[kind] ?? firstKey])));
      setSigningKeyId((current) => current ?? detected.gpgKeys[0]?.keyId ?? null);
    });
  }, []);

  if (!environment) {
    return (
      <Group gap="sm" py="lg">
        <Loader size="sm" />
        <Text size="sm" c="dimmed">
          {t.detecting}
        </Text>
      </Group>
    );
  }

  if (!environment.gitVersion) {
    return (
      <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />} title={t.notFoundTitle}>
        {t.notFoundBody}
      </Alert>
    );
  }

  const hasSigningKeys = environment.gpgProgram !== null && environment.gpgKeys.length > 0;
  const hasEveryKey = connectedHosts.length > 0 && connectedHosts.every((kind) => sshKeys[kind]);
  const canSubmit = userName.trim() !== '' && userEmail.trim() !== '' && hasEveryKey && (!useSigning || signingKeyId !== null);

  const chooseKey = (kind: CodeHost, path: string | null) => {
    setSshKeys((current) => ({ ...current, [kind]: path ?? undefined }));
    setSshChecks((current) => ({ ...current, [kind]: undefined }));
  };

  const testSsh = async (kind: CodeHost) => {
    const path = sshKeys[kind];
    if (!path) return;
    setTestingHost(kind);
    setSshChecks((current) => ({ ...current, [kind]: undefined }));
    try {
      const check = await coreClient.testSsh(kind, path);
      setSshChecks((current) => ({ ...current, [kind]: check }));
    } catch (e) {
      setSshChecks((current) => ({ ...current, [kind]: { ok: false, message: errorMessage(e) } }));
    } finally {
      setTestingHost(null);
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit) return;
    setIsSaving(true);
    setError(null);
    setIsSaved(false);
    try {
      await saveGitProfile({
        userName,
        userEmail,
        sshKeys: connectedHosts.map((kind) => ({ kind, publicKeyPath: sshKeys[kind] ?? '' })),
        signingKeyId: useSigning ? signingKeyId : null,
      });
      setIsSaved(true);
      onSaved?.();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <Stack component="form" gap="md" onSubmit={submit} data-testid="git-profile-form">
      <Group grow align="flex-start">
        <TextInput label={t.userName} value={userName} onChange={(e) => setUserName(e.currentTarget.value)} required />
        <TextInput label={t.userEmail} value={userEmail} onChange={(e) => setUserEmail(e.currentTarget.value)} required />
      </Group>

      <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)">
        <Group gap="sm" mb="sm" wrap="nowrap">
          <SshKeyIcon />
          <div>
            <Text fw={600} size="sm">
              {t.sshTitle}
            </Text>
            <Text size="xs" c="dimmed">
              {t.sshDescription}
            </Text>
          </div>
        </Group>
        <Stack gap="md">
          {connectedHosts.length === 0 && (
            <Text size="xs" c="dimmed">
              {t.noCodeHost}
            </Text>
          )}
          {connectedHosts.map((kind) => {
            const check = sshChecks[kind];
            return (
              <Stack key={kind} gap="xs" data-testid={`ssh-key-${kind}`}>
                <Group gap="xs" align="flex-end" wrap="nowrap">
                  <IntegrationIcon kind={kind} />
                  <Select
                    size="xs"
                    style={{ flex: 1 }}
                    label={t.keyFor(INTEGRATION_LABEL[kind])}
                    placeholder={environment.sshKeys.length ? t.selectKey : t.noSshKeys}
                    data={environment.sshKeys.map((key) => sshKeyOption(key, m))}
                    value={sshKeys[kind] ?? null}
                    onChange={(value) => chooseKey(kind, value)}
                    allowDeselect={false}
                  />
                  <Button
                    variant="default"
                    size="xs"
                    onClick={() => testSsh(kind)}
                    loading={testingHost === kind}
                    disabled={!sshKeys[kind]}
                  >
                    {m.settings.connection.test}
                  </Button>
                </Group>
                {check && <ConnectionCheckAlert check={check} />}
              </Stack>
            );
          })}
          {environment.sshKeys.length === 0 && (
            <Text size="xs" c="dimmed">
              {t.noSshKeysHint}
            </Text>
          )}
        </Stack>
      </Paper>

      <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)">
        <Group justify="space-between" wrap="nowrap">
          <Group gap="sm" wrap="nowrap">
            <GpgIcon />
            <div>
              <Text fw={600} size="sm">
                {t.gpgTitle}
              </Text>
              <Text size="xs" c="dimmed">
                {t.gpgDescription}
              </Text>
            </div>
          </Group>
          <Switch checked={useSigning} onChange={(e) => setUseSigning(e.currentTarget.checked)} disabled={!hasSigningKeys} />
        </Group>
        {useSigning && hasSigningKeys && (
          <Select
            mt="sm"
            size="xs"
            label={t.gpgKey}
            data={environment.gpgKeys.map((k) => ({ value: k.keyId, label: `${k.keyId} · ${k.userId}` }))}
            value={signingKeyId}
            onChange={setSigningKeyId}
            allowDeselect={false}
          />
        )}
        {!useSigning && (
          <Alert mt="sm" color="yellow" variant="light" p="xs" icon={<IconAlertTriangle size={16} />}>
            <Text size="xs">{hasSigningKeys ? t.unsignedWarning : t.noGpgKeys}</Text>
          </Alert>
        )}
      </Paper>

      {error && (
        <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />}>
          <Text size="sm">{error}</Text>
        </Alert>
      )}

      {isSaved && (
        <Alert color="green" variant="light" icon={<IconCircleCheck size={16} />}>
          <Text size="sm">{t.saved}</Text>
        </Alert>
      )}

      <Group justify="flex-end">
        <Button type="submit" loading={isSaving} disabled={!canSubmit} data-testid="git-profile-submit">
          {submitLabel}
        </Button>
      </Group>
    </Stack>
  );
}
