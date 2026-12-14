import { ActionIcon, Badge, Group, Paper, Text, Tooltip } from '@mantine/core';
import { IconBrandChrome, IconCpu, IconPencil } from '@tabler/icons-react';

import type { AgentProfile } from '../../core/types';
import { useMessages } from '../../i18n';
import { findModelName, useCoreStore } from '../../stores/useCoreStore';
import { agentEditLabel } from '../../utils/agents';
import { AgentIcon } from '../atoms/AgentIcon';

interface AgentSummaryRowProps {
  agent: AgentProfile;
  onEdit: () => void;
}

/** Agente no catálogo das configurações: aparência, descrição, LLMs e poderes. */
export function AgentSummaryRow({ agent, onEdit }: AgentSummaryRowProps) {
  const t = useMessages().runs.agentSummary;
  const providers = useCoreStore((s) => s.providers);
  const modelNames = agent.models.map((m) => findModelName(providers, m.providerId, m.model));
  const isJudgePanel = (agent.maxModels ?? 0) > 1;
  const hasVisualTesting = agent.capabilities?.includes('visual-browser-testing') ?? false;

  return (
    <Paper withBorder radius="md" p="sm" data-testid={`agent-row-${agent.id}`}>
      <Group gap="sm" wrap="nowrap">
        <AgentIcon appearance={agent.appearance} size={30} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <Group gap={6} wrap="nowrap">
            <Text size="sm" fw={600} truncate="end">
              {agent.name}
            </Text>
            {agent.isBuiltIn && (
              <Badge size="xs" variant="light" color="gray">
                {t.builtInBadge}
              </Badge>
            )}
            {hasVisualTesting && (
              <Tooltip label={t.visualTesting} openDelay={300}>
                <IconBrandChrome size={14} style={{ flexShrink: 0, color: 'var(--o-text-dimmed)' }} />
              </Tooltip>
            )}
          </Group>
          <Text size="xs" c="dimmed" truncate="end">
            {agent.description}
          </Text>
          <Group gap={4} wrap="nowrap" mt={2}>
            <IconCpu size={12} style={{ flexShrink: 0, color: 'var(--o-text-dimmed)' }} />
            <Text size="xs" c={modelNames.length ? 'dimmed' : 'yellow'} truncate="end">
              {agent.usesGlobalModel && modelNames.length > 0 && t.globalPrefix}
              {modelNames.length === 0
                ? agent.usesGlobalModel
                  ? t.usesGlobalNotDefined
                  : t.notDefined
                : isJudgePanel
                  ? t.judges(modelNames)
                  : modelNames[0]}
            </Text>
          </Group>
        </div>
        <Tooltip label={agentEditLabel(agent)} openDelay={300}>
          <ActionIcon variant="subtle" color="gray" onClick={onEdit} aria-label={`${agentEditLabel(agent)}: ${agent.name}`}>
            <IconPencil size={16} />
          </ActionIcon>
        </Tooltip>
      </Group>
    </Paper>
  );
}
