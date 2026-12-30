import { Alert, Badge, Button, Collapse, Group, Loader, Stack, Text } from '@mantine/core';
import { IconChevronDown, IconChevronUp } from '@tabler/icons-react';
import { useState } from 'react';

import { TOOL_ACCESS } from '../../config/tools';
import type { IntegrationKind } from '../../core/types';
import { useToolStore } from '../../stores/useToolStore';
import { useMessages } from '../../i18n';

/** Ferramentas que os agentes usam de uma integração, dentro do cartão da credencial: recolhidas até o usuário abrir. */
export function IntegrationTools({ integration }: { integration: IntegrationKind }) {
  const [expanded, setExpanded] = useState(false);
  const group = useToolStore((s) => s.catalog?.find((g) => g.integration === integration));
  const isLoading = useToolStore((s) => s.isLoadingCatalog);
  const m = useMessages();

  if (!group) return isLoading ? <Loader size="xs" mt="sm" /> : null;
  // Sem conexão o cartão já mostra "Pendente" e o formulário da credencial.
  if (!group.connected) return null;
  if (group.error)
    return (
      <Alert color="red" variant="light" p="xs" mt="sm">
        <Text size="xs">{group.error}</Text>
      </Alert>
    );

  const writes = group.tools.filter((t) => t.access === 'write').length;
  return (
    <Stack gap={6} mt="sm" data-testid={`tools-${integration}`}>
      <Group gap="xs">
        <Text size="sm" c="dimmed">
          {m.settings.integrations.toolsSummary(group.tools.length, writes)}
        </Text>
        <Button
          variant={integration === 'youtrack' ? 'subtle' : 'default'}
          size="compact-xs"
          color="gray"
          rightSection={expanded ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />}
          onClick={() => setExpanded((e) => !e)}
          aria-expanded={expanded}
          data-testid={`tools-${integration}-toggle`}
        >
          {expanded ? m.settings.integrations.hideTools : m.settings.integrations.showTools}
        </Button>
      </Group>
      <Collapse in={expanded}>
        <Stack gap={10} pt={4}>
          {group.tools.map((tool) => (
            <Stack key={tool.name} gap={2}>
              <Group gap={8} wrap="nowrap">
                <Text size="sm" ff="monospace">
                  {tool.name}
                </Text>
                <Badge size="xs" variant="light" color={TOOL_ACCESS[tool.access].color}>
                  {TOOL_ACCESS[tool.access].label}
                </Badge>
              </Group>
              <Text size="xs" c="dimmed" lineClamp={2}>
                {tool.description}
              </Text>
            </Stack>
          ))}
        </Stack>
      </Collapse>
    </Stack>
  );
}

/** O erro ao ler as ferramentas do GitLab e do YouTrack, quando houver. */
export function ToolCatalogError() {
  const catalogError = useToolStore((s) => s.catalogError);
  if (!catalogError) return null;
  return (
    <Alert color="red" variant="light" p="xs">
      <Text size="xs">{catalogError}</Text>
    </Alert>
  );
}
