import { Stack } from '@mantine/core';
import { useEffect } from 'react';

import { integrationGuide } from '../../config/credentialGuides';
import { INTEGRATION_LABEL } from '../../config/tools';
import type { IntegrationKind } from '../../core/types';
import { useSetupStore } from '../../stores/useSetupStore';
import { useToolStore } from '../../stores/useToolStore';
import { useMessages } from '../../i18n';
import { IntegrationIcon } from '../atoms/ServiceIcons';
import { CredentialConnectCard } from '../molecules/CredentialConnectCard';
import { AccountTokens } from './AccountTokens';
import { IntegrationTools } from './IntegrationTools';

const INTEGRATIONS: IntegrationKind[] = ['youtrack', 'gitlab', 'github'];

/** URL já preenchida de quem ainda não conectou: o GitHub fica em github.com (o Enterprise Server troca a URL). */
const DEFAULT_URL: Partial<Record<IntegrationKind, string>> = { github: 'https://github.com' };

/**
 * GitLab ou GitHub (pelo menos um) e o YouTrack (opcional): URL do servidor + token validado na API e guardado no cofre do
 * sistema. Com `withTools`, cada cartão mostra também as ferramentas que os agentes usam da integração (relidas quando uma
 * credencial muda).
 */
export function IntegrationConnections({ withTools = false }: { withTools?: boolean }) {
  const status = useSetupStore((s) => s.status);
  const connectIntegration = useSetupStore((s) => s.connectIntegration);
  const testIntegration = useSetupStore((s) => s.testIntegration);
  const removeIntegration = useSetupStore((s) => s.removeIntegration);
  const loadCatalog = useToolStore((s) => s.loadCatalog);
  const integrations = status?.integrations;
  const m = useMessages();
  const t = m.settings.integrations;

  useEffect(() => {
    if (withTools) void loadCatalog();
  }, [withTools, loadCatalog, integrations]);

  return (
    <Stack gap="sm">
      {INTEGRATIONS.map((kind) => {
        const connection = status?.integrations.find((i) => i.kind === kind);
        return (
          <CredentialConnectCard
            key={kind}
            testId={`integration-${kind}`}
            icon={<IntegrationIcon kind={kind} />}
            title={INTEGRATION_LABEL[kind]}
            connectedLabel={connection ? t.connectedAs(connection.username) : null}
            renderAccounts={
              kind !== 'youtrack'
                ? (actions) => (
                    <AccountTokens
                      key={connection?.baseUrl}
                      kind={kind}
                      username={connection?.username}
                      baseUrl={connection?.baseUrl ?? ''}
                      {...actions}
                    />
                  )
                : undefined
            }
            guide={integrationGuide(kind, m)}
            url={{ label: t.serverUrl, placeholder: t.urlPlaceholders[kind], initialValue: connection?.baseUrl ?? DEFAULT_URL[kind] ?? '' }}
            onConnect={(token, baseUrl) => connectIntegration(kind, baseUrl, token)}
            onTest={() => testIntegration(kind)}
            remove={
              status?.removableIntegrations.includes(kind)
                ? {
                    hint: kind === 'youtrack' ? t.removeYoutrackHint : t.removeHint(INTEGRATION_LABEL[kind]),
                    onRemove: () => removeIntegration(kind),
                  }
                : undefined
            }
          >
            {withTools && <IntegrationTools integration={kind} />}
          </CredentialConnectCard>
        );
      })}
    </Stack>
  );
}
