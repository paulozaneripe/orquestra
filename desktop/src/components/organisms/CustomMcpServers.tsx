import { Alert, Badge, Button, Collapse, Group, Loader, Paper, SegmentedControl, Stack, Switch, Text, Tooltip } from '@mantine/core';
import { IconChevronDown, IconChevronUp, IconPencil, IconPlus, IconRefresh, IconTool, IconTrash } from '@tabler/icons-react';
import { useEffect, useState } from 'react';

import type { McpServerStatus, McpServerView, McpToolView } from '../../core/types';
import { messages, useMessages } from '../../i18n';
import { useMcpServerStore } from '../../stores/useMcpServerStore';
import { useUiStore } from '../../stores/useUiStore';
import { notifyError } from '../../utils/notify';
import { mcpServerColor } from '../../config/tools';
import { CustomMcpIcon, McpServerIcon } from '../atoms/ServiceIcons';
import { deleteButtonProps } from '../molecules/deleteButton';
import classes from './CustomMcpServers.module.css';

/** As duas escolhas de acesso de uma ferramenta personalizada (as mesmas que o núcleo aceita). */
type ChoosableAccess = 'read' | 'command';

/** O ícone de cada servidor, um pouco menor que o do cartão de fora. */
const SERVER_ICON_SIZE = 28;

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

/** As ferramentas do servidor, abertas pelo botão do rodapé do cartão: o nome que os agentes veem e o acesso de cada uma. */
function ServerTools({ server, isBusy }: { server: McpServerView; isBusy: boolean }) {
  const t = useMessages().settings.mcp.custom;
  return (
    <Stack gap={10} px="sm" pb="sm" data-testid="mcp-server-tools">
      <Text size="xs" c="dimmed">
        {t.toolNames(server.prefix)}
      </Text>
      {server.tools.map((tool) => (
        <ToolRow key={tool.name} server={server} tool={tool} isBusy={isBusy} />
      ))}
    </Stack>
  );
}

/** Remover em dois passos, como nas integrações: o primeiro clique pede confirmação e sair do botão desiste. */
function RemoveServerButton({ server }: { server: McpServerView }) {
  const t = useMessages().settings.mcp.custom.actions;
  const remove = useMcpServerStore((s) => s.remove);
  const [isConfirming, setIsConfirming] = useState(false);
  const [isRemoving, setIsRemoving] = useState(false);

  const confirmRemove = async () => {
    setIsRemoving(true);
    try {
      await remove(server.id);
    } catch (e) {
      notifyError(messages().settings.mcp.custom.actions.removeFailed, e);
      setIsRemoving(false);
      setIsConfirming(false);
    }
  };

  return (
    <Tooltip label={t.removeHint} multiline w={280} position="top" disabled={!isConfirming}>
      <Button
        {...deleteButtonProps(isConfirming)}
        size="compact-sm"
        ml="auto"
        leftSection={<IconTrash size={14} />}
        loading={isRemoving}
        onClick={() => (isConfirming ? void confirmRemove() : setIsConfirming(true))}
        onBlur={() => setIsConfirming(false)}
        aria-label={isConfirming ? t.confirmRemove : t.removeLabel(server.name)}
        data-testid="mcp-server-card-remove"
      >
        {isConfirming ? t.confirmRemove : t.remove}
      </Button>
    </Tooltip>
  );
}

/**
 * Cartão de um servidor: no topo, o ícone, o nome, o que ele roda, a situação e o liga/desliga; no rodapé, as ações
 * (ferramentas, reconectar e editar à esquerda; remover à direita).
 */
function ServerCard({ server, color }: { server: McpServerView; color: string }) {
  const t = useMessages().settings.mcp.custom;
  const isBusy = useMcpServerStore((s) => s.busyIds.includes(server.id));
  const { setEnabled, reconnect } = useMcpServerStore.getState();
  const openEditor = useUiStore((s) => s.openMcpServerEditor);
  const [areToolsOpen, setAreToolsOpen] = useState(false);
  const hasTools = server.status === 'connected' && server.tools.length > 0;
  const actionCount = server.tools.filter((tool) => tool.access === 'command').length;
  return (
    <Paper radius="md" withBorder className={classes.card} data-testid={`mcp-server-${server.prefix}`}>
      <Group justify="space-between" wrap="nowrap" gap="sm" p="sm">
        <Group gap="sm" wrap="nowrap" style={{ minWidth: 0 }}>
          <McpServerIcon name={server.name} color={color} size={SERVER_ICON_SIZE} />
          <Stack gap={2} style={{ minWidth: 0 }}>
            <Text fw={600} size="sm" truncate="end">
              {server.name}
            </Text>
            <Text size="xs" c="dimmed" ff="monospace" truncate="end">
              {transportSummary(server)}
            </Text>
          </Stack>
        </Group>
        <Group gap={8} wrap="nowrap" style={{ flexShrink: 0 }}>
          {isBusy ? <Loader size="xs" /> : <StatusBadge server={server} />}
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
        <Alert color="red" variant="light" p="xs" mx="sm" mb="sm">
          <Text size="xs" style={{ whiteSpace: 'pre-wrap' }} data-testid="mcp-server-error">
            {server.error}
          </Text>
        </Alert>
      )}
      <Group gap={4} wrap="nowrap" className={classes.footer}>
        {hasTools && (
          <Button
            variant="subtle"
            color="gray"
            size="compact-sm"
            leftSection={<IconTool size={14} />}
            rightSection={areToolsOpen ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />}
            onClick={() => setAreToolsOpen((open) => !open)}
            aria-expanded={areToolsOpen}
            data-testid="mcp-server-tools-toggle"
          >
            {t.toolsSummary(server.tools.length, actionCount)}
          </Button>
        )}
        {server.enabled && (
          <Button
            variant="subtle"
            color="gray"
            size="compact-sm"
            leftSection={<IconRefresh size={14} />}
            disabled={isBusy}
            onClick={() => void reconnect(server.id).catch((e) => notifyError(messages().settings.mcp.custom.reconnectFailed, e))}
            aria-label={t.reconnect(server.name)}
            data-testid="mcp-server-reconnect"
          >
            {t.actions.reconnect}
          </Button>
        )}
        <Button
          variant="subtle"
          color="gray"
          size="compact-sm"
          leftSection={<IconPencil size={14} />}
          onClick={() => openEditor({ mode: 'edit', serverId: server.id })}
          aria-label={t.edit(server.name)}
          data-testid="mcp-server-edit"
        >
          {t.actions.edit}
        </Button>
        <RemoveServerButton server={server} />
      </Group>
      {hasTools && (
        <Collapse in={areToolsOpen}>
          <ServerTools server={server} isBusy={isBusy} />
        </Collapse>
      )}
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
        {servers?.map((server, position) => (
          <ServerCard key={server.id} server={server} color={mcpServerColor(position)} />
        ))}
      </Stack>
    </Paper>
  );
}
