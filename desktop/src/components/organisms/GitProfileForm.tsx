import { Alert, Button, Group, Loader, Paper, Select, Stack, Switch, Text, TextInput } from '@mantine/core';
import { IconAlertCircle, IconAlertTriangle, IconCircleCheck } from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import { coreClient } from '../../core/coreClient';
import type { GitEnvironment, SshCheck, SshKeyInfo } from '../../core/types';
import { useSetupStore } from '../../stores/useSetupStore';
import { GpgIcon, SshKeyIcon } from '../atoms/ServiceIcons';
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

/** Identidade git própria dos agentes: nome, e-mail, chave SSH (obrigatória, testada no GitLab) e GPG (opcional). */
export function GitProfileForm({ submitLabel, onSaved }: GitProfileFormProps) {
  const profile = useSetupStore((s) => s.status?.git ?? null);
  const saveGitProfile = useSetupStore((s) => s.saveGitProfile);

  const [environment, setEnvironment] = useState<GitEnvironment | null>(null);
  const [userName, setUserName] = useState(profile?.userName ?? '');
  const [userEmail, setUserEmail] = useState(profile?.userEmail ?? '');
  const [gitlabHost, setGitlabHost] = useState(profile?.gitlabHost ?? '');
  const [sshKeyPath, setSshKeyPath] = useState<string | null>(profile?.sshPublicKeyPath ?? null);
  const [useSigning, setUseSigning] = useState(Boolean(profile?.signing));
  const [signingKeyId, setSigningKeyId] = useState<string | null>(profile?.signing?.keyId ?? null);
  const [sshCheck, setSshCheck] = useState<SshCheck | null>(null);
  const [isTesting, setIsTesting] = useState(false);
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
      setSshKeyPath((current) => current ?? detected.sshKeys.find((k) => k.hasPrivateKey)?.publicKeyPath ?? null);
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
  const canTest = gitlabHost.trim() !== '' && sshKeyPath !== null;
  const canSubmit = userName.trim() !== '' && userEmail.trim() !== '' && canTest && (!useSigning || signingKeyId !== null);

  const testSsh = async () => {
    if (!sshKeyPath) return;
    setIsTesting(true);
    setSshCheck(null);
    try {
      setSshCheck(await coreClient.testSsh(gitlabHost, sshKeyPath));
    } catch (e) {
      setSshCheck({ ok: false, message: errorMessage(e) });
    } finally {
      setIsTesting(false);
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit || !sshKeyPath) return;
    setIsSaving(true);
    setError(null);
    setIsSaved(false);
    try {
      await saveGitProfile({
        userName,
        userEmail,
        gitlabHost,
        sshPublicKeyPath: sshKeyPath,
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
        <Stack gap="xs">
          <TextInput
            size="xs"
            label={t.gitlabHost}
            placeholder={t.gitlabHostPlaceholder}
            value={gitlabHost}
            onChange={(e) => {
              setGitlabHost(e.currentTarget.value);
              setSshCheck(null);
            }}
          />
          <Select
            size="xs"
            label={t.key}
            placeholder={environment.sshKeys.length ? t.selectKey : t.noSshKeys}
            data={environment.sshKeys.map((key) => sshKeyOption(key, m))}
            value={sshKeyPath}
            onChange={(value) => {
              setSshKeyPath(value);
              setSshCheck(null);
            }}
            allowDeselect={false}
          />
          {environment.sshKeys.length === 0 && (
            <Text size="xs" c="dimmed">
              {t.noSshKeysHint}
            </Text>
          )}
          <Group gap="xs">
            <Button variant="default" size="xs" onClick={testSsh} loading={isTesting} disabled={!canTest}>
              {m.settings.connection.test}
            </Button>
          </Group>
          {sshCheck && <ConnectionCheckAlert check={sshCheck} />}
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
