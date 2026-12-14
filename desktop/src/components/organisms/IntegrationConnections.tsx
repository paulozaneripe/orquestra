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
import { IntegrationTools } from './IntegrationTools';

const INTEGRATIONS: IntegrationKind[] = ['gitlab', 'youtrack'];

/**
 * GitLab e YouTrack (obrigatórios): URL do servidor + token validado na API e guardado no cofre do sistema. Com `withTools`,
 * cada cartão mostra também as ferramentas que os agentes usam da integração (relidas quando uma credencial muda).
 */
export function IntegrationConnections({ withTools = false }: { withTools?: boolean }) {
  const status = useSetupStore((s) => s.status);
  const connectIntegration = useSetupStore((s) => s.connectIntegration);
  const testIntegration = useSetupStore((s) => s.testIntegration);
  const loadCatalog = useToolStore((s) => s.loadCatalog);
  const gitlabHost = status?.git?.gitlabHost;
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
        // A URL do GitLab é sugerida a partir do host informado na etapa do Git.
        const suggestedUrl = kind === 'gitlab' && gitlabHost ? `https://${gitlabHost}` : '';
        return (
          <CredentialConnectCard
            key={kind}
            testId={`integration-${kind}`}
            icon={<IntegrationIcon kind={kind} />}
            title={INTEGRATION_LABEL[kind]}
            connectedLabel={connection ? t.connectedAs(connection.username) : null}
            guide={integrationGuide(kind, m)}
            url={{ label: t.serverUrl, placeholder: t.urlPlaceholders[kind], initialValue: connection?.baseUrl ?? suggestedUrl }}
            onConnect={(token, baseUrl) => connectIntegration(kind, baseUrl, token)}
            onTest={() => testIntegration(kind)}
          >
            {withTools && <IntegrationTools integration={kind} />}
          </CredentialConnectCard>
        );
      })}
    </Stack>
  );
}
