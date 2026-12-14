import { Stack } from '@mantine/core';

import { providerAccountGuide, usesUserAccount } from '../../config/providerAccountGuides';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { useSetupStore } from '../../stores/useSetupStore';
import { CARD_ICON_SIZE } from '../atoms/ServiceIcons';
import { ProviderIcon } from '../atoms/ProviderIcon';
import { ModelFamilySummary } from '../molecules/ModelFamilySummary';
import { ProviderAccountCard } from '../molecules/ProviderAccountCard';

/** Provedores de LLM pelas CLIs oficiais, logadas com a assinatura do usuário: o núcleo confere a instalação e o login. */
export function ProviderConnections() {
  const providers = useCoreStore((s) => s.providers);
  const credentials = useSetupStore((s) => s.status?.providers ?? []);
  const testProvider = useSetupStore((s) => s.testProvider);
  const signInProvider = useSetupStore((s) => s.signInProvider);
  const cancelSignIn = useSetupStore((s) => s.cancelSignIn);
  const m = useMessages();

  return (
    <Stack gap="sm">
      {providers.filter(usesUserAccount).map((provider) => (
        <ProviderAccountCard
          key={provider.id}
          provider={provider}
          icon={<ProviderIcon providerId={provider.id} size={CARD_ICON_SIZE} />}
          isConnected={credentials.some((c) => c.providerId === provider.id)}
          guide={providerAccountGuide(provider.id, m)}
          onTest={() => testProvider(provider.id)}
          onSignIn={() => signInProvider(provider.id)}
          onCancelSignIn={() => cancelSignIn(provider.id)}
        >
          <ModelFamilySummary models={provider.models} testId={`provider-models-${provider.id}`} />
        </ProviderAccountCard>
      ))}
    </Stack>
  );
}
