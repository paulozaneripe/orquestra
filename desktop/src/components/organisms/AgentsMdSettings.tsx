import { Badge, Group, Paper, SegmentedControl, Stack, Text } from '@mantine/core';
import { IconFileText } from '@tabler/icons-react';
import { useEffect } from 'react';

import { usesUserAccount } from '../../config/providerAccountGuides';
import type { AgentsMdSource, ProviderInfo } from '../../core/types';
import { intlLocale, useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { countAgentsMdChars, providerAgentsMd, useAgentsMdStore } from '../../stores/useAgentsMdStore';
import { useUiStore } from '../../stores/useUiStore';
import { ProviderIcon } from '../atoms/ProviderIcon';
import { CARD_ICON_SIZE } from '../atoms/ServiceIcons';
import { MarkdownSnippetPreview } from '../molecules/MarkdownSnippetPreview';

/** AGENTS.md global: vai para todos os provedores que não escolheram um próprio. */
function GlobalAgentsMdCard({ providers }: { providers: ProviderInfo[] }) {
  const settings = useAgentsMdStore((s) => s.settings);
  const openEditor = useUiStore((s) => s.openAgentsMdEditor);
  const m = useMessages();
  if (!settings) return null;

  const t = m.settings.agentsMd;
  const usingGlobal = providers.filter((p) => providerAgentsMd(settings, p.id).source === 'global');
  return (
    <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)" data-testid="agents-md-global">
      <Stack gap="sm">
        <Group gap="sm" wrap="nowrap">
          <IconFileText size={CARD_ICON_SIZE} color="var(--o-accent)" />
          <Text fw={600} size="sm">
            {t.globalTitle}
          </Text>
        </Group>
        <Group gap={6}>
          <Text size="xs" c="dimmed">
            {t.usedBy}
          </Text>
          {usingGlobal.length === 0 ? (
            <Text size="xs" c="dimmed" fs="italic">
              {t.noProvider}
            </Text>
          ) : (
            usingGlobal.map((p) => (
              <Badge key={p.id} size="sm" variant="light" tt="none">
                {p.name}
              </Badge>
            ))
          )}
        </Group>
        <MarkdownSnippetPreview
          value={settings.global}
          maxChars={settings.maxChars}
          onEdit={() => openEditor({ scope: 'global' })}
          testId="agents-md-global"
          emptyText={t.empty}
        />
      </Stack>
    </Paper>
  );
}

/** Cartão de um provedor: usar o AGENTS.md global ou um texto específico. */
function ProviderAgentsMdCard({ provider }: { provider: ProviderInfo }) {
  const settings = useAgentsMdStore((s) => s.settings);
  const saveProvider = useAgentsMdStore((s) => s.saveProvider);
  const openEditor = useUiStore((s) => s.openAgentsMdEditor);
  const m = useMessages();
  if (!settings) return null;

  const t = m.settings.agentsMd;
  const choice = providerAgentsMd(settings, provider.id);
  const globalLength = countAgentsMdChars(settings.global);
  return (
    <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)" data-testid={`agents-md-${provider.id}`}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap">
          <Group gap="sm" wrap="nowrap">
            <ProviderIcon providerId={provider.id} size={CARD_ICON_SIZE} />
            <Text fw={600} size="sm">
              {provider.name} · {provider.vendor}
            </Text>
          </Group>
          <SegmentedControl
            size="xs"
            value={choice.source}
            // Trocar a origem grava na hora; o texto específico continua guardado para quando voltar.
            onChange={(source) => void saveProvider(provider.id, source as AgentsMdSource, choice.content)}
            data={[
              { value: 'global', label: t.useGlobal },
              { value: 'custom', label: t.useCustom },
            ]}
          />
        </Group>
        {choice.source === 'global' ? (
          <Text size="xs" c="dimmed">
            {globalLength > 0 ? t.receivesGlobal(globalLength.toLocaleString(intlLocale())) : t.globalEmpty}
          </Text>
        ) : (
          <>
            <Text size="xs" c="dimmed">
              {t.customOnly(provider.name)}
            </Text>
            <MarkdownSnippetPreview
              value={choice.content}
              maxChars={settings.maxChars}
              onEdit={() => openEditor({ scope: 'provider', providerId: provider.id })}
              testId={`agents-md-${provider.id}`}
              emptyText={t.empty}
            />
          </>
        )}
      </Stack>
    </Paper>
  );
}

/** Aba AGENTS.md dos provedores: o texto global e a escolha de cada provedor. */
export function AgentsMdSettings() {
  const providers = useCoreStore((s) => s.providers).filter(usesUserAccount);
  const load = useAgentsMdStore((s) => s.load);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <Stack gap="sm">
      <GlobalAgentsMdCard providers={providers} />
      {providers.map((provider) => (
        <ProviderAgentsMdCard key={provider.id} provider={provider} />
      ))}
    </Stack>
  );
}
