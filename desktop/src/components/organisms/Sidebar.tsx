import { Box, Group, Loader, Menu, ScrollArea, Stack, Text } from '@mantine/core';
import {
  IconLayoutSidebar,
  IconListNumbers,
  IconMessageCircle,
  IconPlugConnected,
  IconPlus,
  IconSearch,
  IconSettings,
  IconSparkles,
  IconTopologyStar3,
} from '@tabler/icons-react';
import { useMemo } from 'react';

import { resolveQueueAgents } from '../../hooks/useCurrentQueue';
import { useMessages } from '../../i18n';
import { selectCurrentQueueId, useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { useUiStore } from '../../stores/useUiStore';
import { groupByRecency } from '../../utils/dates';
import { Logo } from '../atoms/Logo';
import { TooltipIconButton } from '../atoms/TooltipIconButton';
import { ChatListItem } from '../molecules/ChatListItem';
import { QueueListItem } from '../molecules/QueueListItem';
import { SidebarNavItem } from '../molecules/SidebarNavItem';
import { UserIdentity } from '../molecules/UserIdentity';
import classes from './Sidebar.module.css';

export function Sidebar() {
  const m = useMessages();
  const conversations = useChatStore((s) => s.conversations);
  const activeConversationId = useChatStore((s) => s.activeConversationId);
  const streaming = useChatStore((s) => s.streamingByConversation);
  const currentQueueId = useChatStore(selectCurrentQueueId);
  const isLoadingMore = useChatStore((s) => s.isLoadingMoreConversations);
  const {
    openConversation,
    startFreeChat,
    startQueueChat,
    describeQueueInFreeChat,
    deleteConversation,
    renameConversation,
    loadMoreConversations,
  } = useChatStore.getState();
  const agents = useCoreStore((s) => s.agents);
  const queues = useCoreStore((s) => s.queues);
  const { toggleSidebar } = useSettingsStore.getState();
  const openSettings = useUiStore((s) => s.openSettings);
  const openQueueEditor = useUiStore((s) => s.openQueueEditor);
  const openSearch = useUiStore((s) => s.openSearch);
  const openRunOverview = useUiStore((s) => s.openRunOverview);
  const isRunOverviewOpen = useUiStore((s) => s.mainView === 'runOverview');

  const groups = useMemo(() => groupByRecency(conversations, (c) => c.updatedAt), [conversations]);

  return (
    <Box className={classes.sidebar} component="nav">
      <Group justify="space-between" className={`${classes.top} drag`}>
        <Logo size={26} withText />
        <TooltipIconButton label={m.chat.sidebar.close} onClick={toggleSidebar}>
          <IconLayoutSidebar size={20} />
        </TooltipIconButton>
      </Group>

      <Stack gap={2} px={8}>
        <SidebarNavItem icon={<IconMessageCircle size={18} />} label={m.chat.freeChat} onClick={startFreeChat} testId="new-chat" />
        <SidebarNavItem icon={<IconSearch size={18} />} label={m.chat.sidebar.searchChats} onClick={openSearch} testId="open-search" />
        <SidebarNavItem
          icon={<IconTopologyStar3 size={18} />}
          label={m.chat.runOverview}
          isActive={isRunOverviewOpen}
          onClick={openRunOverview}
          testId="open-run-overview"
        />
        <SidebarNavItem icon={<IconPlugConnected size={18} />} label={m.chat.sidebar.mcpIntegrations} onClick={() => openSettings('mcp')} />
      </Stack>

      {/* Próxima página de conversas ao chegar no fim da lista. */}
      <ScrollArea className={classes.scroll} type="hover" scrollbarSize={6} onBottomReached={() => void loadMoreConversations()}>
        <Group justify="space-between" wrap="nowrap" className={classes.sectionHeader}>
          <Text className={classes.sectionTitle}>{m.chat.sidebar.queues}</Text>
          {/* Duas formas de criar: montar no editor ou descrever no chat livre, onde a IA cria a fila e os agentes. */}
          <Menu position="bottom-end" width={260} shadow="md">
            <Menu.Target>
              <TooltipIconButton label={m.chat.sidebar.createQueue} size="sm" testId="create-queue">
                <IconPlus size={16} />
              </TooltipIconButton>
            </Menu.Target>
            <Menu.Dropdown>
              <Menu.Item
                leftSection={<IconListNumbers size={16} />}
                onClick={() => openQueueEditor({ mode: 'create' })}
                data-testid="create-queue-build"
              >
                <Text size="sm">{m.chat.sidebar.buildQueue}</Text>
                <Text size="xs" c="dimmed">
                  {m.chat.sidebar.buildQueueHint}
                </Text>
              </Menu.Item>
              <Menu.Item
                leftSection={<IconSparkles size={16} color="var(--mantine-color-grape-5)" />}
                onClick={describeQueueInFreeChat}
                data-testid="create-queue-describe"
              >
                <Text size="sm">{m.chat.sidebar.describeQueue}</Text>
                <Text size="xs" c="dimmed">
                  {m.chat.sidebar.describeQueueHint}
                </Text>
              </Menu.Item>
            </Menu.Dropdown>
          </Menu>
        </Group>
        <Stack gap={2} px={8}>
          {queues.map((queue) => (
            <QueueListItem
              key={queue.id}
              queue={queue}
              agents={resolveQueueAgents(queue, agents)}
              isActive={!isRunOverviewOpen && queue.id === currentQueueId}
              onSelect={() => startQueueChat(queue.id)}
              onEdit={() => openQueueEditor({ mode: 'edit', queueId: queue.id })}
            />
          ))}
        </Stack>

        {groups.map((group) => (
          <div key={group.label}>
            <Text className={classes.sectionLabel}>{group.label}</Text>
            <Stack gap={1} px={8}>
              {group.items.map((c) => (
                <ChatListItem
                  key={c.id}
                  title={c.title}
                  isActive={!isRunOverviewOpen && c.id === activeConversationId}
                  isStreaming={Boolean(streaming[c.id])}
                  onSelect={() => void openConversation(c.id)}
                  onRename={(title) => renameConversation(c.id, title)}
                  onDelete={() => void deleteConversation(c.id)}
                />
              ))}
            </Stack>
          </div>
        ))}
        {isLoadingMore && (
          <Group justify="center" py={10}>
            <Loader size="xs" />
          </Group>
        )}
        {conversations.length === 0 && (
          <Text size="xs" c="dimmed" px={18} pt={16}>
            {m.chat.conversationsEmpty}
          </Text>
        )}
      </ScrollArea>

      <Group className={classes.footer} justify="space-between" wrap="nowrap">
        <UserIdentity />
        <TooltipIconButton label={m.chat.sidebar.settings} onClick={() => openSettings()} testId="open-settings">
          <IconSettings size={20} />
        </TooltipIconButton>
      </Group>
    </Box>
  );
}
