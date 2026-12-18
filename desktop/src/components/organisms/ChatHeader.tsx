import { Badge, Group, Text } from '@mantine/core';
import { IconEdit, IconLayoutSidebar } from '@tabler/icons-react';

import { useMessages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { useUiStore } from '../../stores/useUiStore';
import { StatusDot } from '../atoms/StatusDot';
import { TooltipIconButton } from '../atoms/TooltipIconButton';
import { LanguageQuickPicker } from '../molecules/LanguageQuickPicker';
import { ThemeQuickPicker } from '../molecules/ThemeQuickPicker';
import classes from './ChatHeader.module.css';

export function ChatHeader() {
  const m = useMessages();
  const coreStatus = useCoreStore((s) => s.status);
  const systemInfo = useCoreStore((s) => s.systemInfo);
  const isSidebarOpen = useSettingsStore((s) => s.isSidebarOpen);
  const { toggleSidebar } = useSettingsStore.getState();
  const startFreeChat = useChatStore((s) => s.startFreeChat);
  // Chat novo, ainda sem mensagens: o título só nasce com o primeiro conteúdo.
  const conversationTitle =
    useChatStore((s) => s.conversations.find((c) => c.id === s.activeConversationId)?.title) ?? m.chat.header.untitled;
  const isRunOverviewOpen = useUiStore((s) => s.mainView === 'runOverview');
  // Com o painel Acompanhar execuções aberto, o título é o mesmo nome do item da barra lateral.
  const title = isRunOverviewOpen ? m.chat.runOverview : conversationTitle;

  return (
    <Group className={`${classes.header} drag`} justify="space-between" wrap="nowrap" data-find-anchor>
      <Group gap={4} wrap="nowrap" className={classes.titleArea}>
        {!isSidebarOpen && (
          <>
            <TooltipIconButton label={m.chat.header.openSidebar} onClick={toggleSidebar}>
              <IconLayoutSidebar size={20} />
            </TooltipIconButton>
            <TooltipIconButton label={m.chat.header.newFreeChat} onClick={startFreeChat}>
              <IconEdit size={20} />
            </TooltipIconButton>
          </>
        )}
        <Text fw={500} size="md" truncate="end" px={8} title={title} data-testid="chat-title">
          {title}
        </Text>
      </Group>

      <Group gap={6} wrap="nowrap" className={classes.actions}>
        <Badge
          variant="light"
          color="gray"
          radius="sm"
          tt="none"
          leftSection={<StatusDot status={coreStatus} size={7} />}
          className="no-drag"
        >
          {systemInfo ? m.chat.header.coreVersion(systemInfo.version) : m.chat.header.core}
        </Badge>
        <LanguageQuickPicker />
        <ThemeQuickPicker />
      </Group>
    </Group>
  );
}
