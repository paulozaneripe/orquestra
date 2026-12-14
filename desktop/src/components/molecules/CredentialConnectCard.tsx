import { Alert, Anchor, Badge, Button, Group, Paper, PasswordInput, Stack, Text, TextInput } from '@mantine/core';
import { IconAlertCircle, IconCircleCheck, IconKey } from '@tabler/icons-react';
import { useState, type FormEvent, type ReactNode } from 'react';

import type { CredentialGuide } from '../../config/credentialGuides';
import { useMessages } from '../../i18n';
import { errorMessage } from '../../utils/errors';

interface CredentialConnectCardProps {
  icon: ReactNode;
  title: string;
  /** Situação confirmada pelo serviço (ex.: "Conectado como @ana"); `null` enquanto não conectado. */
  connectedLabel: string | null;
  guide: CredentialGuide;
  /** Endereço do servidor, apenas para serviços self-hosted. */
  url?: { label: string; placeholder: string; initialValue: string };
  onConnect: (secret: string, url: string) => Promise<void>;
  testId?: string;
  children?: ReactNode;
}

/** Cartão que valida uma credencial no serviço antes de guardá-la no cofre do sistema. */
export function CredentialConnectCard({
  icon,
  title,
  connectedLabel,
  guide,
  url,
  onConnect,
  testId,
  children,
}: CredentialConnectCardProps) {
  const [isEditing, setIsEditing] = useState(connectedLabel === null);
  const [urlValue, setUrlValue] = useState(url?.initialValue ?? '');
  const [secret, setSecret] = useState('');
  const [isConnecting, setIsConnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const m = useMessages();
  const t = m.settings.integrations;

  const helpUrl = guide.helpUrl(urlValue.trim().replace(/\/+$/, ''));
  const canSubmit = secret.trim() !== '' && (!url || urlValue.trim() !== '');

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit) return;
    setIsConnecting(true);
    setError(null);
    try {
      await onConnect(secret, urlValue);
      setSecret('');
      setIsEditing(false);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setIsConnecting(false);
    }
  };

  return (
    <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)" data-testid={testId}>
      <Group justify="space-between" wrap="nowrap">
        <Group gap="sm" wrap="nowrap">
          {icon}
          <Text fw={600} size="sm">
            {title}
          </Text>
        </Group>
        {connectedLabel !== null ? (
          <Badge color="green" variant="light" leftSection={<IconCircleCheck size={12} />} tt="none">
            {connectedLabel}
          </Badge>
        ) : (
          <Badge color="gray" variant="light">
            {m.settings.connection.pending}
          </Badge>
        )}
      </Group>

      {!isEditing && (
        <Button variant="subtle" size="compact-xs" mt="xs" onClick={() => setIsEditing(true)}>
          {t.changeCredential}
        </Button>
      )}

      {isEditing && (
        <Stack component="form" gap="xs" mt="sm" onSubmit={submit}>
          {url && (
            <TextInput
              size="xs"
              label={url.label}
              placeholder={url.placeholder}
              value={urlValue}
              onChange={(e) => setUrlValue(e.currentTarget.value)}
            />
          )}
          <PasswordInput
            size="xs"
            label={guide.secretLabel}
            leftSection={<IconKey size={14} />}
            value={secret}
            onChange={(e) => setSecret(e.currentTarget.value)}
            autoComplete="off"
          />
          <Text size="xs" c="dimmed">
            {guide.hint}{' '}
            {helpUrl && (
              <Anchor href={helpUrl} target="_blank" size="xs">
                {t.openPage}
              </Anchor>
            )}
          </Text>
          {error && (
            <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />} p="xs">
              <Text size="xs">{error}</Text>
            </Alert>
          )}
          <Group gap="xs">
            <Button type="submit" size="xs" loading={isConnecting} disabled={!canSubmit}>
              {t.validateAndSave}
            </Button>
            {connectedLabel !== null && (
              <Button variant="subtle" size="xs" color="gray" onClick={() => setIsEditing(false)} disabled={isConnecting}>
                {m.common.actions.cancel}
              </Button>
            )}
          </Group>
        </Stack>
      )}
      {children}
    </Paper>
  );
}
