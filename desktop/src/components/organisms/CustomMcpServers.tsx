import {
  ActionIcon,
  Alert,
  Badge,
  Button,
  Collapse,
  Group,
  Loader,
  Paper,
  SegmentedControl,
  Stack,
  Switch,
  Text,
  Tooltip,
} from '@mantine/core';
import { IconChevronDown, IconChevronUp, IconPencil, IconPlus, IconRefresh } from '@tabler/icons-react';
import { useEffect, useState } from 'react';

import type { McpServerStatus, McpServerView, McpToolView } from '../../core/types';
import { messages, useMessages } from '../../i18n';
import { useMcpServerStore } from '../../stores/useMcpServerStore';
import { useUiStore } from '../../stores/useUiStore';
import { notifyError } from '../../utils/notify';
import { CustomMcpIcon } from '../atoms/ServiceIcons';

/** As duas escolhas de acesso de uma ferramenta personalizada (as mesmas que o núcleo aceita). */
type ChoosableAccess = 'read' | 'command';

const STATUS_COLOR: Record<McpServerStatus, string> = {
  connected: 'green',
  failed: 'red',
  disabled: 'gray',
  pending: 'blue',
};

/** O que o servidor roda: o comando com os argumentos ou o endereço. */
function transportSummary(server: McpServerView): string {
  const { transport } = server;
  return transport.type === 'stdio' ? [transport.command, ...transport.args].join(' ') : transport.url;
}

function StatusBadge({ server }: { server: McpServerView }) {
  const t = useMessages().settings.mcp.custom.status;
  const label = server.status === 'connected' ? t.connected(server.tools.length) : t[server.status];
  return (
    <Badge
      size="sm"
      variant="light"
      tt="none"
      color={STATUS_COLOR[server.status]}
      style={{ flexShrink: 0 }}
      data-testid="mcp-server-status"
    >
      {label}
    </Badge>
  );
}

function ToolRow({ server, tool, isBusy }: { server: McpServerView; tool: McpToolView; isBusy: boolean }) {
  const t = useMessages().settings.mcp.custom;
  const setToolAccess = useMcpServerStore((s) => s.setToolAccess);
  const access = tool.access as ChoosableAccess;
  const isChosen = tool.access !== tool.defaultAccess;
  return (
    <Stack gap={2} data-testid={`mcp-tool-${tool.name}`}>
      <Group gap={8} wrap="nowrap" justify="space-between">
        <Text size="sm" ff="monospace" truncate="end">
          {tool.name}
        </Text>
        <SegmentedControl
          size="xs"
          value={access}
          disabled={isBusy}
          onChange={(value) =>
            void setToolAccess(server.id, tool.name, value as ChoosableAccess).catch((e) =>
              notifyError(messages().settings.mcp.custom.accessFailed, e),
            )
          }
          data={[
            { value: 'read', label: t.toolAccess.read },
            { value: 'command', label: t.toolAccess.command },
          ]}
          aria-label={t.toolAccessLabel(tool.name)}
          style={{ flexShrink: 0 }}
        />
      </Group>
      {tool.description && (
        <Text size="xs" c="dimmed" lineClamp={2}>
          {tool.description}
        </Text>
      )}
      {isChosen && (
        <Text size="xs" c="dimmed" fs="italic">
          {t.chosenAccess(t.toolAccess[tool.defaultAccess as ChoosableAccess])}
        </Text>
      )}
    </Stack>
  );
}

function ServerTools({ server, isBusy }: { server: McpServerView; isBusy: boolean }) {
  const [expanded, setExpanded] = useState(false);
  const m = useMessages();
  const t = m.settings.mcp.custom;
  if (server.tools.length === 0) return null;
  const actions = server.tools.filter((tool) => tool.access === 'command').length;
  return (
    <Stack gap={6} mt="sm">
      <Group gap="xs">
        <Text size="sm" c="dimmed">
          {t.toolsSummary(server.tools.length, actions)}
        </Text>
        <Button
          variant="subtle"
          size="compact-xs"
          color="gray"
          rightSection={expanded ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />}
          onClick={() => setExpanded((e) => !e)}
          aria-expanded={expanded}
          data-testid="mcp-server-tools-toggle"
        >
          {expanded ? m.settings.integrations.hideTools : m.settings.integrations.showTools}
        </Button>
      </Group>
      <Collapse in={expanded}>
        <Stack gap={10} pt={4}>
          <Text size="xs" c="dimmed">
            {t.toolNames(server.prefix)}
          </Text>
          {server.tools.map((tool) => (
            <ToolRow key={tool.name} server={server} tool={tool} isBusy={isBusy} />
          ))}
        </Stack>
      </Collapse>
    </Stack>
  );
}

function ServerCard({ server }: { server: McpServerView }) {
  const t = useMessages().settings.mcp.custom;
  const isBusy = useMcpServerStore((s) => s.busyIds.includes(server.id));
  const { setEnabled, reconnect } = useMcpServerStore.getState();
  const openEditor = useUiStore((s) => s.openMcpServerEditor);
  return (
    <Paper p="sm" radius="md" withBorder data-testid={`mcp-server-${server.prefix}`}>
      <Group justify="space-between" wrap="nowrap" gap="sm">
        <Stack gap={2} style={{ minWidth: 0 }}>
          <Text fw={600} size="sm" truncate="end">
            {server.name}
          </Text>
          <Text size="xs" c="dimmed" ff="monospace" truncate="end">
            {transportSummary(server)}
          </Text>
        </Stack>
        <Group gap={6} wrap="nowrap" style={{ flexShrink: 0 }}>
          {isBusy ? <Loader size="xs" /> : <StatusBadge server={server} />}
          {server.enabled && (
            <Tooltip label={t.reconnect(server.name)}>
              <ActionIcon
                variant="subtle"
                color="gray"
                disabled={isBusy}
                onClick={() => void reconnect(server.id).catch((e) => notifyError(messages().settings.mcp.custom.reconnectFailed, e))}
                aria-label={t.reconnect(server.name)}
                data-testid="mcp-server-reconnect"
              >
                <IconRefresh size={16} />
              </ActionIcon>
            </Tooltip>
          )}
          <Tooltip label={t.edit(server.name)}>
            <ActionIcon
              variant="subtle"
              color="gray"
              onClick={() => openEditor({ mode: 'edit', serverId: server.id })}
              aria-label={t.edit(server.name)}
              data-testid="mcp-server-edit"
            >
              <IconPencil size={16} />
            </ActionIcon>
          </Tooltip>
          <Switch
            checked={server.enabled}
            disabled={isBusy}
            onChange={(e) =>
              void setEnabled(server.id, e.currentTarget.checked).catch((err) =>
                notifyError(messages().settings.mcp.custom.toggleFailed, err),
              )
            }
            aria-label={t.toggle(server.name)}
            data-testid="mcp-server-enabled"
          />
        </Group>
      </Group>
      {server.status === 'failed' && server.error && (
        <Alert color="red" variant="light" p="xs" mt="sm">
          <Text size="xs" style={{ whiteSpace: 'pre-wrap' }} data-testid="mcp-server-error">
            {server.error}
          </Text>
        </Alert>
      )}
      {server.status === 'connected' && <ServerTools server={server} isBusy={isBusy} />}
    </Paper>
  );
}

/**
 * Cartão dos servidores MCP personalizados, no mesmo formato do GitLab e do YouTrack: o botão de adicionar no topo e,
 * dentro, cada servidor com a situação, o liga/desliga e as ferramentas com o acesso escolhido.
 */
export function CustomMcpServers() {
  const servers = useMcpServerStore((s) => s.servers);
  const isLoading = useMcpServerStore((s) => s.isLoading);
  const loadError = useMcpServerStore((s) => s.loadError);
  const load = useMcpServerStore((s) => s.load);
  const openEditor = useUiStore((s) => s.openMcpServerEditor);
  const t = useMessages().settings.mcp.custom;

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <Paper p="md" radius="md" withBorder bg="var(--o-main-bg)" data-testid="custom-mcp-servers">
      <Group justify="space-between" wrap="nowrap" gap="sm">
        <Group gap="sm" wrap="nowrap" style={{ minWidth: 0 }}>
          <CustomMcpIcon />
          <Stack gap={2} style={{ minWidth: 0 }}>
            <Text fw={600} size="sm">
              {t.title}
            </Text>
            <Text size="xs" c="dimmed">
              {t.description}
            </Text>
          </Stack>
        </Group>
        <Button
          size="xs"
          leftSection={<IconPlus size={14} />}
          onClick={() => openEditor({ mode: 'create' })}
          style={{ flexShrink: 0 }}
          data-testid="mcp-server-add"
        >
          {t.add}
        </Button>
      </Group>
      <Stack gap="sm" mt="md">
        {loadError && (
          <Alert color="red" variant="light" p="xs">
            <Text size="xs">
              {t.loadFailed}: {loadError}
            </Text>
          </Alert>
        )}
        {servers === null && isLoading && <Loader size="xs" />}
        {servers?.length === 0 && (
          <Text size="sm" c="dimmed">
            {t.empty}
          </Text>
        )}
        {servers?.map((server) => (
          <ServerCard key={server.id} server={server} />
        ))}
      </Stack>
    </Paper>
  );
}
