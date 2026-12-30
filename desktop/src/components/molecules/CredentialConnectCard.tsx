import { Alert, Anchor, Button, Group, Paper, PasswordInput, Stack, Text, TextInput, Tooltip } from '@mantine/core';
import { IconAlertCircle, IconArrowsExchange, IconKey, IconTrash } from '@tabler/icons-react';
import { useState, type FormEvent, type ReactNode } from 'react';

import type { CredentialGuide } from '../../config/credentialGuides';
import type { ConnectionCheck } from '../../core/types';
import { useMessages } from '../../i18n';
import { errorMessage } from '../../utils/errors';
import { ConnectionCheckAlert } from './ConnectionCheckAlert';
import { ConnectionStatusBadge } from './ConnectionStatusBadge';
import { deleteButtonProps } from './deleteButton';

interface CredentialConnectCardProps {
  icon: ReactNode;
  title: string;
  /** Situação confirmada pelo serviço (ex.: "Conectado como @ana"); `null` enquanto não conectado. */
  connectedLabel: string | null;
  guide: CredentialGuide;
  /** Endereço do servidor, apenas para serviços self-hosted. */
  url?: { label: string; placeholder: string; initialValue: string };
  onConnect: (secret: string, url: string) => Promise<void>;
  /** Confere de novo, no serviço, a credencial já salva. */
  onTest: () => Promise<ConnectionCheck>;
  /** Desconecta, em dois passos (o segundo confirma); ausente quando a conexão não pode sair agora. */
  remove?: { hint: string; onRemove: () => Promise<void> };
  renderAccounts?: (actions: {
    setCheck: (check: ConnectionCheck | null) => void;
    change: () => void;
    test: () => Promise<void>;
    busy: boolean;
    remove?: { hint: string; confirm: () => Promise<void> };
  }) => ReactNode;
  testId?: string;
  children?: ReactNode;
}

/** Cartão que valida uma credencial no serviço antes de guardá-la no cofre do sistema, e depois a troca ou testa de novo. */
export function CredentialConnectCard({
  icon,
  title,
  connectedLabel,
  guide,
  url,
  onConnect,
  onTest,
  remove,
  testId,
  renderAccounts,
  children,
}: CredentialConnectCardProps) {
  const [isEditing, setIsEditing] = useState(!renderAccounts && connectedLabel === null);
  const [urlValue, setUrlValue] = useState(url?.initialValue ?? '');
  const [secret, setSecret] = useState('');
  const [isConnecting, setIsConnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isTesting, setIsTesting] = useState(false);
  const [check, setCheck] = useState<ConnectionCheck | null>(null);
  const [isConfirmingRemove, setIsConfirmingRemove] = useState(false);
  const [isRemoving, setIsRemoving] = useState(false);
  const m = useMessages();
  const t = m.settings.integrations;

  const helpUrl = guide.helpUrl(urlValue.trim().replace(/\/+$/, ''));
  const canSubmit = secret.trim() !== '' && (!url || urlValue.trim() !== '');

  const test = async () => {
    setIsTesting(true);
    if (!renderAccounts) setCheck(null);
    try {
      setCheck(await onTest());
    } catch (e) {
      setCheck({ ok: false, message: errorMessage(e) });
    } finally {
      setIsTesting(false);
    }
  };

  const removeConnection = async () => {
    if (!remove) return;
    setIsRemoving(true);
    setCheck(null);
    try {
      await remove.onRemove();
      setUrlValue(url?.initialValue ?? '');
      setIsEditing(!renderAccounts);
    } catch (e) {
      setCheck({ ok: false, message: errorMessage(e) });
    } finally {
      setIsRemoving(false);
      setIsConfirmingRemove(false);
    }
  };

  const startEditing = () => {
    setCheck(null);
    setIsEditing(true);
  };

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
      {renderAccounts && !isEditing ? (
        <Stack gap="sm">
          {renderAccounts({
            setCheck,
            change: startEditing,
            test,
            busy: isTesting || isRemoving,
            remove: remove ? { hint: remove.hint, confirm: removeConnection } : undefined,
          })}
          {check && <ConnectionCheckAlert check={check} testId={testId && `${testId}-check`} />}
        </Stack>
      ) : (
        <Group justify="space-between" wrap="nowrap">
          <Group gap="sm" wrap="nowrap">
            {icon}
            <Text fw={600} size="sm">
              {title}
            </Text>
          </Group>
          <ConnectionStatusBadge connectedLabel={connectedLabel} />
        </Group>
      )}

      {!isEditing && !renderAccounts && (
        <Stack gap="xs" mt="sm">
          <Group gap="xs">
            <Button
              variant="default"
              size="xs"
              leftSection={<IconArrowsExchange size={14} />}
              disabled={isTesting || isRemoving}
              onClick={startEditing}
              data-testid={testId && `${testId}-change`}
            >
              {t.changeCredential}
            </Button>
            <Button variant="default" size="xs" loading={isTesting} onClick={() => test()} data-testid={testId && `${testId}-test`}>
              {m.settings.connection.test}
            </Button>
            {remove && (
              <Tooltip label={remove.hint} multiline w={280} position="top" disabled={!isConfirmingRemove}>
                <Button
                  {...deleteButtonProps(isConfirmingRemove)}
                  size="xs"
                  ml="auto"
                  leftSection={<IconTrash size={14} />}
                  loading={isRemoving}
                  disabled={isTesting}
                  onClick={() => (isConfirmingRemove ? void removeConnection() : setIsConfirmingRemove(true))}
                  onBlur={() => setIsConfirmingRemove(false)}
                  data-testid={testId && `${testId}-remove`}
                >
                  {isConfirmingRemove ? t.confirmRemove : t.remove}
                </Button>
              </Tooltip>
            )}
          </Group>
          {check && <ConnectionCheckAlert check={check} testId={testId && `${testId}-check`} />}
        </Stack>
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
            <Button type="submit" variant={renderAccounts ? 'outline' : 'filled'} size="xs" loading={isConnecting} disabled={!canSubmit}>
              {t.validateAndSave}
            </Button>
            {(renderAccounts || connectedLabel !== null) && (
              <Button
                variant={renderAccounts ? 'default' : 'subtle'}
                size="xs"
                color="gray"
                onClick={() => {
                  setSecret('');
                  setError(null);
                  setUrlValue(url?.initialValue ?? '');
                  setIsEditing(false);
                }}
                disabled={isConnecting}
              >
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
