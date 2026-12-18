import { Badge, Button, Group, Paper, Select, SimpleGrid, Stack, Switch, Text, TextInput, Tooltip } from '@mantine/core';
import { IconCircleCheck, IconCircleX, IconCopy } from '@tabler/icons-react';

import { INTEGRATION_LABEL } from '../../config/tools';
import type { CodeHost, GitEnvironment, SshCheck } from '../../core/types';
import { useMessages } from '../../i18n';
import { IntegrationIcon } from '../atoms/ServiceIcons';
import { SignedCommitIcon } from '../atoms/SignedCommitIcon';
import { ConnectionCheckAlert } from './ConnectionCheckAlert';

/** O que a pessoa escolhe para um host na etapa do Git. */
export interface HostIdentityDraft {
  userName: string;
  userEmail: string;
  publicKeyPath: string | null;
  useSigning: boolean;
  signingKeyId: string | null;
}

/** Campos que "Copiar do ..." leva de um host para outro: a chave SSH é de cada host. */
export const copyableIdentity = ({ userName, userEmail, useSigning, signingKeyId }: HostIdentityDraft) => ({
  userName,
  userEmail,
  useSigning,
  signingKeyId,
});

/** Rascunho completo: nome, e-mail, chave SSH e, com a assinatura ligada, a chave GPG. */
export const isIdentityDraftComplete = (draft: HostIdentityDraft) =>
  draft.userName.trim() !== '' &&
  draft.userEmail.trim() !== '' &&
  draft.publicKeyPath !== null &&
  (!draft.useSigning || draft.signingKeyId !== null);

interface HostIdentityCardProps {
  kind: CodeHost;
  /** Host da integração (`gitlab.empresa.com`). */
  host: string;
  draft: HostIdentityDraft;
  environment: GitEnvironment;
  check: SshCheck | undefined;
  isTesting: boolean;
  /** Host de onde copiar nome, e-mail e GPG; ausente no primeiro cartão. */
  copySource?: CodeHost;
  onChange: (changes: Partial<HostIdentityDraft>) => void;
  onCopy: () => void;
  onTestSsh: () => void;
}

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** Selo "Verified" dos commits assinados, como o GitLab e o GitHub o chamam: a roseta e a palavra em verde. */
function VerifiedLabel() {
  return (
    <Text span inherit c="green.6" fw={500} style={{ whiteSpace: 'nowrap' }}>
      <SignedCommitIcon size={14} style={{ verticalAlign: -3, marginRight: 3 }} />
      Verified
    </Text>
  );
}

/** Identidade git dos agentes num host: nome, e-mail, chave SSH (testada no host) e assinatura GPG. */
export function HostIdentityCard({
  kind,
  host,
  draft,
  environment,
  check,
  isTesting,
  copySource,
  onChange,
  onCopy,
  onTestSsh,
}: HostIdentityCardProps) {
  const m = useMessages();
  const t = m.settings.git;
  const label = INTEGRATION_LABEL[kind];
  const hasSigningKeys = environment.gpgProgram !== null && environment.gpgKeys.length > 0;

  const keyOptions = environment.sshKeys.map((key) => {
    const details = [key.keyType, key.comment].filter(Boolean).join(' · ');
    return {
      value: key.publicKeyPath,
      label: `${fileName(key.publicKeyPath)}${details ? ` (${details})` : ''}${key.hasPrivateKey ? '' : t.noPrivateKey}`,
      disabled: !key.hasPrivateKey,
    };
  });

  return (
    <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)" data-testid={`git-identity-${kind}`}>
      <Group justify="space-between" wrap="nowrap" mb="sm">
        <Group gap="sm" wrap="nowrap" miw={0}>
          <IntegrationIcon kind={kind} />
          <div style={{ minWidth: 0 }}>
            <Text fw={600} size="sm">
              {label}
            </Text>
            <Text size="xs" c="dimmed" truncate>
              {host}
            </Text>
          </div>
        </Group>
        <Group gap="xs" wrap="nowrap">
          {check && (
            <Badge
              size="sm"
              variant="light"
              color={check.ok ? 'green' : 'red'}
              leftSection={check.ok ? <IconCircleCheck size={12} /> : <IconCircleX size={12} />}
            >
              {check.ok ? t.sshOk : t.sshFailed}
            </Badge>
          )}
          {copySource && (
            <Tooltip label={t.copyFromHint} openDelay={300} multiline w={260}>
              <Button
                variant="default"
                size="xs"
                leftSection={<IconCopy size={14} />}
                onClick={onCopy}
                data-testid={`git-identity-copy-${kind}`}
              >
                {t.copyFrom(INTEGRATION_LABEL[copySource])}
              </Button>
            </Tooltip>
          )}
        </Group>
      </Group>

      <Stack gap="sm">
        <SimpleGrid cols={2} spacing="sm">
          <TextInput
            size="xs"
            label={t.userName}
            value={draft.userName}
            onChange={(e) => onChange({ userName: e.currentTarget.value })}
            required
          />
          <TextInput
            size="xs"
            label={t.userEmail}
            value={draft.userEmail}
            onChange={(e) => onChange({ userEmail: e.currentTarget.value })}
            required
          />
        </SimpleGrid>

        <Group gap="xs" align="flex-end" wrap="nowrap">
          <Select
            size="xs"
            style={{ flex: 1 }}
            label={t.sshKey}
            placeholder={environment.sshKeys.length ? t.selectKey : t.noSshKeys}
            data={keyOptions}
            value={draft.publicKeyPath}
            onChange={(value) => onChange({ publicKeyPath: value })}
            allowDeselect={false}
            required
          />
          <Button variant="default" size="xs" onClick={onTestSsh} loading={isTesting} disabled={!draft.publicKeyPath}>
            {m.settings.connection.test}
          </Button>
        </Group>
        {check && !check.ok && <ConnectionCheckAlert check={check} />}

        <Stack gap={6}>
          <Switch
            size="sm"
            label={t.signCommits}
            checked={draft.useSigning && hasSigningKeys}
            onChange={(e) => onChange({ useSigning: e.currentTarget.checked })}
            disabled={!hasSigningKeys}
          />
          {draft.useSigning && hasSigningKeys ? (
            <Select
              size="xs"
              aria-label={t.gpgKey}
              data={environment.gpgKeys.map((key) => ({ value: key.keyId, label: `${key.keyId} · ${key.userId}` }))}
              value={draft.signingKeyId}
              onChange={(value) => onChange({ signingKeyId: value })}
              allowDeselect={false}
            />
          ) : (
            <Text size="xs" c="dimmed">
              {hasSigningKeys ? (
                <>
                  {t.unsignedWarning.before} <VerifiedLabel />
                  {t.unsignedWarning.after}
                </>
              ) : (
                t.noGpgKeys
              )}
            </Text>
          )}
        </Stack>
      </Stack>
    </Paper>
  );
}
