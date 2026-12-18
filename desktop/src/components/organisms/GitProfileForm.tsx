import { Alert, Button, Group, Loader, Stack, Text } from '@mantine/core';
import { IconAlertCircle, IconCircleCheck } from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import { CODE_HOSTS } from '../../config/tools';
import { coreClient } from '../../core/coreClient';
import type { CodeHost, GitEnvironment, HostGitIdentity, SshCheck, SshKeyInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { useSetupStore } from '../../stores/useSetupStore';
import { errorMessage } from '../../utils/errors';
import { copyableIdentity, HostIdentityCard, isIdentityDraftComplete, type HostIdentityDraft } from '../molecules/HostIdentityCard';

interface GitProfileFormProps {
  submitLabel: string;
  onSaved?: () => void;
}

type ByHost<T> = Partial<Record<CodeHost, T>>;

/** Host do endereço da integração (`https://gitlab.empresa.com/` -> `gitlab.empresa.com`). */
function hostOf(baseUrl: string): string {
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
}

/**
 * Chave mais provável do host: a que cita o host no nome ou no comentário; senão, a primeira que não cita outro host de
 * código; senão, a primeira com chave privada.
 */
function suggestedKey(environment: GitEnvironment, kind: CodeHost, host: string): string | null {
  const usable = environment.sshKeys.filter((key) => key.hasPrivateKey);
  const textOf = (key: SshKeyInfo) => `${key.publicKeyPath} ${key.comment}`.toLowerCase();
  const hostWord = host.split('.')[0].toLowerCase();
  const otherHosts = CODE_HOSTS.filter((other) => other !== kind);
  const own = usable.find((key) => textOf(key).includes(kind) || (hostWord !== '' && textOf(key).includes(hostWord)));
  const neutral = usable.find((key) => !otherHosts.some((other) => textOf(key).includes(other)));
  return (own ?? neutral ?? usable[0])?.publicKeyPath ?? null;
}

/** Chave GPG do e-mail dos commits; senão, a primeira. */
function suggestedSigningKey(environment: GitEnvironment, email: string): string | null {
  const byEmail = email.trim() !== '' && environment.gpgKeys.find((key) => key.userId.toLowerCase().includes(email.trim().toLowerCase()));
  return (byEmail || environment.gpgKeys[0])?.keyId ?? null;
}

/** Rascunho inicial de um host: a identidade salva dele; senão, as sugestões da máquina (~/.gitconfig e ~/.ssh). */
function initialDraft(saved: HostGitIdentity | undefined, environment: GitEnvironment, kind: CodeHost, host: string): HostIdentityDraft {
  if (saved) {
    return {
      userName: saved.userName,
      userEmail: saved.userEmail,
      publicKeyPath: saved.publicKeyPath,
      useSigning: saved.signing !== null,
      signingKeyId: saved.signing?.keyId ?? suggestedSigningKey(environment, saved.userEmail),
    };
  }
  return {
    userName: environment.suggestedUserName ?? '',
    userEmail: environment.suggestedUserEmail ?? '',
    publicKeyPath: suggestedKey(environment, kind, host),
    useSigning: false,
    signingKeyId: suggestedSigningKey(environment, environment.suggestedUserEmail ?? ''),
  };
}

/**
 * Identidade git dos agentes, um cartão por host de código conectado: nome, e-mail, chave SSH (obrigatória, testada no
 * host) e assinatura GPG (opcional). Um host conectado depois aparece na hora, com as sugestões da máquina.
 */
export function GitProfileForm({ submitLabel, onSaved }: GitProfileFormProps) {
  const profile = useSetupStore((s) => s.status?.git ?? null);
  const integrations = useSetupStore((s) => s.status?.integrations);
  const saveGitProfile = useSetupStore((s) => s.saveGitProfile);
  const connectedHosts = CODE_HOSTS.flatMap((kind) => {
    const connection = integrations?.find((integration) => integration.kind === kind);
    return connection ? [{ kind, host: hostOf(connection.baseUrl) }] : [];
  });

  const [environment, setEnvironment] = useState<GitEnvironment | null>(null);
  // Só o que a pessoa mudou; o resto vem do rascunho inicial de cada host.
  const [drafts, setDrafts] = useState<ByHost<HostIdentityDraft>>({});
  const [sshChecks, setSshChecks] = useState<ByHost<SshCheck>>({});
  const [testingHost, setTestingHost] = useState<CodeHost | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isSaved, setIsSaved] = useState(false);
  const m = useMessages();
  const t = m.settings.git;

  useEffect(() => {
    void coreClient.detectGit().then(setEnvironment);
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

  const draftOf = (kind: CodeHost, host: string) =>
    drafts[kind] ??
    initialDraft(
      profile?.identities.find((identity) => identity.kind === kind),
      environment,
      kind,
      host,
    );
  const canSubmit = connectedHosts.length > 0 && connectedHosts.every(({ kind, host }) => isIdentityDraftComplete(draftOf(kind, host)));

  const change = (kind: CodeHost, host: string, changes: Partial<HostIdentityDraft>) => {
    setDrafts((current) => ({ ...current, [kind]: { ...(current[kind] ?? draftOf(kind, host)), ...changes } }));
    if ('publicKeyPath' in changes) setSshChecks((current) => ({ ...current, [kind]: undefined }));
    setIsSaved(false);
  };

  const testSsh = async (kind: CodeHost, host: string) => {
    const path = draftOf(kind, host).publicKeyPath;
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
        identities: connectedHosts.map(({ kind, host }) => {
          const draft = draftOf(kind, host);
          return {
            kind,
            userName: draft.userName,
            userEmail: draft.userEmail,
            publicKeyPath: draft.publicKeyPath ?? '',
            signingKeyId: draft.useSigning ? draft.signingKeyId : null,
          };
        }),
      });
      setIsSaved(true);
      onSaved?.();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setIsSaving(false);
    }
  };

  const [first] = connectedHosts;

  return (
    <Stack component="form" gap="md" onSubmit={submit} data-testid="git-profile-form">
      {connectedHosts.length === 0 && (
        <Text size="sm" c="dimmed">
          {t.noCodeHost}
        </Text>
      )}
      {connectedHosts.map(({ kind, host }) => (
        <HostIdentityCard
          key={kind}
          kind={kind}
          host={host}
          draft={draftOf(kind, host)}
          environment={environment}
          check={sshChecks[kind]}
          isTesting={testingHost === kind}
          copySource={first && first.kind !== kind ? first.kind : undefined}
          onChange={(changes) => change(kind, host, changes)}
          onCopy={() => first && change(kind, host, copyableIdentity(draftOf(first.kind, first.host)))}
          onTestSsh={() => void testSsh(kind, host)}
        />
      ))}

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

      <Group justify="space-between" align="center" wrap="nowrap" gap="md">
        <Text size="xs" c="dimmed">
          {environment.sshKeys.length === 0 ? t.noSshKeysHint : t.sshNote}
        </Text>
        <Button type="submit" loading={isSaving} disabled={!canSubmit} style={{ flexShrink: 0 }} data-testid="git-profile-submit">
          {submitLabel}
        </Button>
      </Group>
    </Stack>
  );
}
