import { Anchor, Badge, Button, Group, List, Paper, Stack, Text } from '@mantine/core';
import { IconAlertTriangle, IconArrowsExchange, IconCircleCheck, IconLogin, IconUserCircle, IconX } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';

import { providerPlanName, type ProviderAccountGuide } from '../../config/providerAccountGuides';
import type { ConnectionCheck, ProviderInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { errorMessage } from '../../utils/errors';
import { ConnectionCheckAlert } from './ConnectionCheckAlert';

type AccountAction = 'test' | 'sign-in';

interface ProviderAccountCardProps {
  provider: ProviderInfo;
  icon: ReactNode;
  /** O provedor já passou no teste de conexão na configuração inicial. */
  isConnected: boolean;
  guide: ProviderAccountGuide | undefined;
  /** Testa a conexão no núcleo: CLI logada e um pedido real e curto ao modelo. */
  onTest: () => Promise<ConnectionCheck>;
  /** Abre o login da CLI no navegador, espera a pessoa entrar e testa (`null` = cancelado). Com a conta pronta, troca de
   * conta: o login novo substitui o atual só quando termina. */
  onSignIn: () => Promise<ConnectionCheck | null>;
  /** Encerra o login aberto (a pessoa fechou o navegador ou desistiu). */
  onCancelSignIn: () => Promise<void>;
  children?: ReactNode;
}

/** Cartão de um provedor que roda pela CLI oficial: a conta logada, como instalar e entrar quando falta, trocar de conta e
 * o teste de conexão. */
export function ProviderAccountCard({
  provider,
  icon,
  isConnected,
  guide,
  onTest,
  onSignIn,
  onCancelSignIn,
  children,
}: ProviderAccountCardProps) {
  const [runningAction, setRunningAction] = useState<AccountAction | null>(null);
  const [check, setCheck] = useState<ConnectionCheck | null>(null);
  const isReady = provider.status === 'ready';
  const m = useMessages();
  const t = m.settings.providers.card;

  const run = async (action: AccountAction) => {
    setRunningAction(action);
    setCheck(null);
    try {
      setCheck(await (action === 'sign-in' ? onSignIn() : onTest()));
    } catch (e) {
      setCheck({ ok: false, message: errorMessage(e) });
    } finally {
      setRunningAction(null);
    }
  };

  // O login pendente termina sozinho, sem resultado, quando o núcleo encerra a CLI.
  const cancelSignIn = async () => {
    try {
      await onCancelSignIn();
    } catch (e) {
      setCheck({ ok: false, message: errorMessage(e) });
    }
  };

  return (
    <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)" data-testid={`provider-${provider.id}`}>
      <Group justify="space-between" wrap="nowrap">
        <Group gap="sm" wrap="nowrap">
          {icon}
          <Stack gap={0}>
            <Text fw={600} size="sm">
              {provider.name} · {provider.vendor}
            </Text>
            <Text size="xs" c="dimmed">
              {t.viaCli(guide?.cliName ?? provider.name)}
            </Text>
          </Stack>
        </Group>
        <StatusBadge isConnected={isConnected} isReady={isReady} />
      </Group>

      {!isReady && (
        <Stack gap="xs" mt="sm">
          {provider.statusDetail && (
            <Text size="xs" c="orange">
              {provider.statusDetail}
            </Text>
          )}
          {guide && (
            <List size="xs" type="ordered" spacing={4}>
              <List.Item>
                {t.installStep(guide.cliName)}{' '}
                <Anchor href={guide.installUrl} target="_blank" size="xs">
                  {t.viewInstall}
                </Anchor>
              </List.Item>
              <List.Item>{t.signInStep(guide.account)}</List.Item>
            </List>
          )}
        </Stack>
      )}

      {isReady && provider.account && <SignedInAccount email={provider.account.email} plan={provider.account.plan} />}

      {runningAction === 'sign-in' && (
        <Text size="xs" c="dimmed" mt="xs">
          {isReady ? t.switchWaiting : t.signInWaiting}
        </Text>
      )}

      <Stack gap="xs" mt="sm">
        <Group gap="xs">
          <Button
            size="xs"
            variant={isReady ? 'default' : 'filled'}
            leftSection={isReady ? <IconArrowsExchange size={14} /> : <IconLogin size={14} />}
            loading={runningAction === 'sign-in'}
            disabled={runningAction === 'test'}
            onClick={() => run('sign-in')}
            data-testid={`provider-sign-in-${provider.id}`}
          >
            {isReady ? t.switchAccount : t.signIn}
          </Button>
          {runningAction === 'sign-in' && (
            <Button size="xs" variant="default" leftSection={<IconX size={14} />} onClick={() => cancelSignIn()}>
              {m.common.actions.cancel}
            </Button>
          )}
          <Button
            variant="default"
            size="xs"
            loading={runningAction === 'test'}
            disabled={runningAction === 'sign-in'}
            onClick={() => run('test')}
            data-testid={`provider-test-${provider.id}`}
          >
            {m.settings.connection.test}
          </Button>
        </Group>
        {check && <ConnectionCheckAlert check={check} testId={`provider-check-${provider.id}`} />}
      </Stack>
      {children}
    </Paper>
  );
}

/** Quem está logado e o plano, o que a CLI informar. */
function SignedInAccount({ email, plan }: { email: string | null; plan: string | null }) {
  const t = useMessages().settings.providers.card;
  const parts = [email && t.signedInAs(email), plan && providerPlanName(plan)].filter(Boolean);
  if (parts.length === 0) return null;
  return (
    <Group gap={6} mt="sm" wrap="nowrap" data-testid="provider-account">
      <IconUserCircle size={16} color="var(--o-text-dimmed)" />
      <Text size="sm" truncate="end">
        {parts.join(' · ')}
      </Text>
    </Group>
  );
}

function StatusBadge({ isConnected, isReady }: { isConnected: boolean; isReady: boolean }) {
  const m = useMessages();
  if (isConnected && isReady)
    return (
      <Badge color="green" variant="light" leftSection={<IconCircleCheck size={12} />} tt="none">
        {m.settings.providers.card.connected}
      </Badge>
    );
  if (isConnected)
    return (
      <Badge color="orange" variant="light" leftSection={<IconAlertTriangle size={12} />} tt="none">
        {m.settings.providers.card.needsAttention}
      </Badge>
    );
  return (
    <Badge color="gray" variant="light">
      {m.settings.connection.pending}
    </Badge>
  );
}
