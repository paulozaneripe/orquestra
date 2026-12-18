import { Button, Group, Paper, SegmentedControl, Select, SimpleGrid, Stack, Text, TextInput } from '@mantine/core';
import { IconRosetteDiscountCheck } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import { INTEGRATION_LABEL } from '../../config/tools';
import type { CodeHost, GitEnvironment, SshCheck } from '../../core/types';
import { useMessages } from '../../i18n';
import { GpgIcon, IntegrationIcon, SshKeyIcon } from '../atoms/ServiceIcons';
import { ConnectionCheckAlert } from './ConnectionCheckAlert';
import { ConnectionStatusBadge } from './ConnectionStatusBadge';
import classes from './HostIdentityCard.module.css';

/** O que a pessoa escolhe para um host na etapa do Git. */
export interface HostIdentityDraft {
  userName: string;
  userEmail: string;
  publicKeyPath: string | null;
  useSigning: boolean;
  signingKeyId: string | null;
}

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
  /** "Conectado como @ana" quando a chave foi aceita no host (no último teste ou ao salvar); `null` enquanto pendente. */
  connectedLabel: string | null;
  environment: GitEnvironment;
  check: SshCheck | undefined;
  isTesting: boolean;
  onChange: (changes: Partial<HostIdentityDraft>) => void;
  onTestSsh: () => void;
}

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

interface SigningControlProps {
  kind: CodeHost;
  isSigned: boolean;
  hasSigningKeys: boolean;
  onChange: (isSigned: boolean) => void;
  /** Escolha da chave GPG, mostrada ao lado quando assina. */
  keyField: ReactNode;
}

type SigningChoice = 'unsigned' | 'signed';

/** Opção "Verified" do controle da assinatura: a roseta e o nome, como o selo aparece no GitLab e no GitHub. */
function VerifiedOption() {
  return (
    <Group gap={6} wrap="nowrap" justify="center">
      <IconRosetteDiscountCheck size={14} />
      <span>Verified</span>
    </Group>
  );
}

/**
 * Assinatura GPG de um host em controle segmentado: "Sem assinatura" ou "Verified" (o selo dos commits assinados, em verde
 * claro quando escolhido). Assinando, a chave GPG vem ao lado; sem assinar, o aviso do push. Sem chave GPG na máquina, fica
 * desativado e explica como criar uma.
 */
function SigningControl({ kind, isSigned, hasSigningKeys, onChange, keyField }: SigningControlProps) {
  const t = useMessages().settings.git;
  const hint = hasSigningKeys ? t.unsignedHint : t.noGpgKeys;
  return (
    <Stack gap={4}>
      <Text size="xs" fw={500}>
        {t.signCommits}
      </Text>
      <Group gap="xs" wrap="nowrap" align="center">
        <SegmentedControl
          size="xs"
          value={isSigned ? 'signed' : 'unsigned'}
          onChange={(value) => onChange((value as SigningChoice) === 'signed')}
          disabled={!hasSigningKeys}
          classNames={{ indicator: isSigned ? classes.signedIndicator : undefined, label: isSigned ? classes.signingLabel : undefined }}
          data={[
            { value: 'unsigned', label: t.unsigned },
            { value: 'signed', label: <VerifiedOption /> },
          ]}
          style={{ flexShrink: 0 }}
          data-testid={`git-signing-${kind}`}
        />
        {isSigned ? (
          <div style={{ flex: 1, minWidth: 0 }}>{keyField}</div>
        ) : (
          <Text size="xs" c="dimmed">
            {hint}
          </Text>
        )}
      </Group>
    </Stack>
  );
}

/** Identidade git dos agentes num host: nome, e-mail, chave SSH (testada no host) e assinatura GPG. */
export function HostIdentityCard({
  kind,
  host,
  draft,
  connectedLabel,
  environment,
  check,
  isTesting,
  onChange,
  onTestSsh,
}: HostIdentityCardProps) {
  const m = useMessages();
  const t = m.settings.git;
  const label = INTEGRATION_LABEL[kind];
  const hasSigningKeys = environment.gpgProgram !== null && environment.gpgKeys.length > 0;
  const isSigned = draft.useSigning && hasSigningKeys;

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
        <ConnectionStatusBadge connectedLabel={connectedLabel} testId={`git-identity-${kind}-status`} />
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
            leftSection={<SshKeyIcon />}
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
        {check && <ConnectionCheckAlert check={check} testId={`git-identity-${kind}-check`} />}

        <SigningControl
          kind={kind}
          isSigned={isSigned}
          hasSigningKeys={hasSigningKeys}
          onChange={(useSigning) => onChange({ useSigning })}
          keyField={
            <Select
              size="xs"
              aria-label={t.gpgKey}
              leftSection={<GpgIcon />}
              data={environment.gpgKeys.map((key) => ({ value: key.keyId, label: `${key.keyId} · ${key.userId}` }))}
              value={draft.signingKeyId}
              onChange={(value) => onChange({ signingKeyId: value })}
              allowDeselect={false}
            />
          }
        />
      </Stack>
    </Paper>
  );
}
