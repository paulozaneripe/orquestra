import { Button, Group, Modal, SimpleGrid, Stack, Table, Tabs, Text, Title } from '@mantine/core';
import {
  IconAdjustments,
  IconBell,
  IconFileText,
  IconFolders,
  IconGitBranch,
  IconInfoCircle,
  IconKey,
  IconKeyboard,
  IconListCheck,
  IconPalette,
  IconPlugConnected,
  IconRobot,
  IconSparkles,
  IconUserCheck,
} from '@tabler/icons-react';
import type { ReactNode } from 'react';

import { CHANGELOG } from '../../config/changelog';
import { useCoreStore } from '../../stores/useCoreStore';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { useSetupStore } from '../../stores/useSetupStore';
import { useWhatsNewStore } from '../../stores/useWhatsNewStore';
import { selectIsStackedEditorOpen, useUiStore, type SettingsTab } from '../../stores/useUiStore';
import { THEMES } from '../../theme/themes';
import { DashedAddButton } from '../atoms/DashedAddButton';
import { Logo } from '../atoms/Logo';
import { AgentModelTableRow, GlobalModelTableRow } from '../molecules/AgentModelTableRow';
import { ModelTable, ModelTableFullRow } from '../molecules/ModelTable';
import { OrchestratorModelRow } from '../molecules/OrchestratorModelRow';
import { PILL_TABS_PROPS } from '../molecules/pillTabs';
import { ThemeOption } from '../molecules/ThemeOption';
import { AgentsMdSettings } from './AgentsMdSettings';
import { CustomMcpServers } from './CustomMcpServers';
import { GitProfileForm } from './GitProfileForm';
import { IntegrationConnections } from './IntegrationConnections';
import { NotificationSettings } from './NotificationSettings';
import { ToolCatalogError } from './IntegrationTools';
import { ProviderConnections } from './ProviderConnections';
import { RepositoryRoots } from './RepositoryRoots';
import classes from './SettingsModal.module.css';
import { useMessages } from '../../i18n';
import { LanguageSelect } from '../molecules/LanguageSelect';
import { useShortcutHelpStore } from '../../stores/useShortcutHelpStore';
import { UpdateSection } from './UpdateSection';

function Section({ title, description, children }: { title: string; description?: string; children: ReactNode }) {
  return (
    <Stack gap="sm">
      <div>
        <Title order={5}>{title}</Title>
        {description && (
          <Text size="xs" c="dimmed">
            {description}
          </Text>
        )}
      </div>
      {children}
    </Stack>
  );
}

function GeneralPanel() {
  const startReview = useSetupStore((s) => s.startReview);
  const closeSettings = useUiStore((s) => s.closeSettings);
  const openShortcuts = useShortcutHelpStore((s) => s.open);
  const m = useMessages();
  return (
    <Stack gap="lg">
      <Section title={m.app.language.label} description={m.app.language.description}>
        <LanguageSelect />
      </Section>
      <Section title={m.settings.general.setupTitle} description={m.settings.general.setupDescription}>
        <Group>
          <Button
            variant="default"
            leftSection={<IconListCheck size={16} />}
            onClick={() => {
              closeSettings();
              startReview();
            }}
            data-testid="reopen-setup"
          >
            {m.settings.general.reopenSetup}
          </Button>
        </Group>
      </Section>
      <Section title={m.app.shortcuts.title}>
        <Group>
          <Button variant="default" leftSection={<IconKeyboard size={16} />} onClick={openShortcuts} data-testid="open-shortcuts">
            {m.app.shortcuts.showAll}
          </Button>
        </Group>
      </Section>
    </Stack>
  );
}

/** A aba Agentes: uma tabela com o LLM global, o do Orquestrador e o de cada agente, trocados na própria linha. */
function AgentsPanel() {
  const agents = useCoreStore((s) => s.agents);
  const openAgentEditor = useUiStore((s) => s.openAgentEditor);
  const m = useMessages();
  // O Assistente fica de fora: ele é o chat livre e usa o modelo do compositor.
  const orchestrated = agents.filter((a) => a.isOrchestrated);
  return (
    <Section title={m.settings.agents.title} description={m.settings.agents.description}>
      <ModelTable>
        <GlobalModelTableRow />
        <OrchestratorModelRow hasExamples />
        <ModelTableFullRow>
          <Text size="xs" c="dimmed">
            {m.settings.agents.queueAgents}
          </Text>
        </ModelTableFullRow>
        {orchestrated.map((agent) => (
          <AgentModelTableRow key={agent.id} agent={agent} onEdit={() => openAgentEditor({ mode: 'edit', agentId: agent.id })} />
        ))}
        <ModelTableFullRow>
          <DashedAddButton
            label={m.settings.agents.create}
            onClick={() => openAgentEditor({ mode: 'create' })}
            data-testid="create-agent"
          />
        </ModelTableFullRow>
      </ModelTable>
    </Section>
  );
}

function AppearancePanel() {
  const themeId = useSettingsStore((s) => s.themeId);
  const setTheme = useSettingsStore((s) => s.setTheme);
  const m = useMessages();
  const renderGroup = (scheme: 'light' | 'dark') => (
    <SimpleGrid cols={4} spacing="sm" verticalSpacing="sm">
      {THEMES.filter((t) => t.scheme === scheme).map((theme) => (
        <ThemeOption key={theme.id} theme={theme} isSelected={theme.id === themeId} onSelect={() => setTheme(theme.id)} />
      ))}
    </SimpleGrid>
  );
  return (
    <Stack gap="lg">
      <Section title={m.settings.appearance.lightTitle}>{renderGroup('light')}</Section>
      <Section title={m.settings.appearance.darkTitle} description={m.settings.appearance.darkDescription}>
        {renderGroup('dark')}
      </Section>
    </Stack>
  );
}

/** Subabas de Provedores; rótulo e descrição ficam em `settings.providers.subtabs[textKey]`. */
const PROVIDER_SUBTABS = [
  { value: 'credentials', textKey: 'credentials', icon: <IconUserCheck size={15} />, panel: ProviderConnections },
  { value: 'agents-md', textKey: 'agentsMd', icon: <IconFileText size={15} />, panel: AgentsMdSettings },
] as const;

function ProvidersPanel() {
  const m = useMessages();
  return (
    <Section title={m.settings.providers.title}>
      <Tabs defaultValue="credentials" {...PILL_TABS_PROPS}>
        <Tabs.List>
          {PROVIDER_SUBTABS.map((tab) => (
            <Tabs.Tab key={tab.value} value={tab.value} leftSection={tab.icon} data-testid={`providers-subtab-${tab.value}`}>
              {m.settings.providers.subtabs[tab.textKey].label}
            </Tabs.Tab>
          ))}
        </Tabs.List>
        {PROVIDER_SUBTABS.map(({ value, textKey, panel: Panel }) => (
          <Tabs.Panel key={value} value={value}>
            <Stack gap="sm">
              <Text size="xs" c="dimmed">
                {m.settings.providers.subtabs[textKey].description}
              </Text>
              <Panel />
            </Stack>
          </Tabs.Panel>
        ))}
      </Tabs>
    </Section>
  );
}

function NotificationsPanel() {
  const m = useMessages();
  return (
    <Section title={m.settings.notifications.title} description={m.settings.notifications.description}>
      <NotificationSettings />
    </Section>
  );
}

function McpPanel() {
  const m = useMessages();
  return (
    <Section title={m.settings.mcp.title} description={m.settings.mcp.description}>
      <IntegrationConnections withTools />
      <ToolCatalogError />
      <CustomMcpServers />
    </Section>
  );
}

function GitPanel() {
  const m = useMessages();
  return (
    <Section title={m.settings.git.title} description={m.settings.git.description}>
      <GitProfileForm submitLabel={m.settings.git.testAndSave} />
    </Section>
  );
}

function RepositoriesPanel() {
  const m = useMessages();
  return (
    <Section title={m.settings.repositories.title} description={m.settings.repositories.description}>
      <RepositoryRoots />
    </Section>
  );
}

function AboutPanel() {
  const systemInfo = useCoreStore((s) => s.systemInfo);
  const appInfo = useCoreStore((s) => s.appInfo);
  const m = useMessages();
  const about = m.settings.about;
  const rows: [string, string][] = [
    [about.app, appInfo?.appVersion ?? '-'],
    ['Electron', appInfo?.electronVersion ?? '-'],
    ['Chromium', appInfo?.chromeVersion ?? '-'],
    [about.core, systemInfo ? `${systemInfo.name} ${systemInfo.version} (${systemInfo.core})` : about.offline],
    [about.protocol, systemInfo ? `JSON-RPC 2.0 via stdio · v${systemInfo.protocolVersion}` : '-'],
  ];
  return (
    <Stack gap="lg">
      <Group gap="md">
        <Logo size={44} />
        <div>
          <Title order={4}>{m.common.appName}</Title>
          <Text size="sm" c="dimmed">
            {about.tagline}
          </Text>
        </div>
      </Group>
      <Table withRowBorders={false} verticalSpacing={6}>
        <Table.Tbody>
          {rows.map(([label, value]) => (
            <Table.Tr key={label}>
              <Table.Td w={140}>
                <Text size="sm" c="dimmed">
                  {label}
                </Text>
              </Table.Td>
              <Table.Td>
                <Text size="sm">{value}</Text>
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      <Button
        variant="light"
        leftSection={<IconSparkles size={16} />}
        w="fit-content"
        onClick={() => useWhatsNewStore.getState().open(CHANGELOG, 'history')}
        data-testid="open-whats-new"
      >
        {m.app.whatsNew.openHistory}
      </Button>
      <Section title={m.app.updates.sectionTitle}>
        <UpdateSection />
      </Section>
    </Stack>
  );
}

/** O rótulo de cada aba fica em `settings.modal.tabs[value]`. */
interface SettingsTabDefinition {
  value: SettingsTab;
  icon: ReactNode;
  panel: () => ReactNode;
  /** Seções de conexão: ao sair, resultados de teste, erros e tokens digitados são descartados; ao voltar, tudo começa do zero. */
  resetsOnLeave?: boolean;
}

const TABS: SettingsTabDefinition[] = [
  { value: 'general', icon: <IconAdjustments size={16} />, panel: GeneralPanel },
  { value: 'agents', icon: <IconRobot size={16} />, panel: AgentsPanel },
  { value: 'appearance', icon: <IconPalette size={16} />, panel: AppearancePanel },
  { value: 'notifications', icon: <IconBell size={16} />, panel: NotificationsPanel },
  { value: 'providers', icon: <IconKey size={16} />, panel: ProvidersPanel, resetsOnLeave: true },
  { value: 'mcp', icon: <IconPlugConnected size={16} />, panel: McpPanel, resetsOnLeave: true },
  { value: 'git', icon: <IconGitBranch size={16} />, panel: GitPanel, resetsOnLeave: true },
  { value: 'repositories', icon: <IconFolders size={16} />, panel: RepositoriesPanel },
  { value: 'about', icon: <IconInfoCircle size={16} />, panel: AboutPanel },
];

export function SettingsModal() {
  const settingsTab = useUiStore((s) => s.settingsTab);
  const isStackedEditorOpen = useUiStore(selectIsStackedEditorOpen);
  const { openSettings, closeSettings } = useUiStore.getState();
  const m = useMessages();

  return (
    <Modal
      opened={settingsTab !== null}
      onClose={closeSettings}
      closeOnEscape={!isStackedEditorOpen}
      title={m.settings.modal.title}
      // Na medida do rodapé de um servidor MCP com Confirmar remoção, sem reticências (ver .panel para a altura).
      size={892}
      radius="lg"
      centered
      classNames={{ content: classes.content, header: classes.header, body: classes.body }}
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
    >
      <Tabs
        orientation="vertical"
        value={settingsTab ?? 'general'}
        onChange={(value) => value && openSettings(value as SettingsTab)}
        variant="pills"
        classNames={{ list: classes.tabList, panel: classes.panel, tab: classes.tab }}
        keepMounted={false}
      >
        <Tabs.List>
          {TABS.map((tab) => (
            <Tabs.Tab key={tab.value} value={tab.value} leftSection={tab.icon} data-testid={`settings-tab-${tab.value}`}>
              {m.settings.modal.tabs[tab.value]}
            </Tabs.Tab>
          ))}
        </Tabs.List>
        {TABS.map(({ value, panel: Panel, resetsOnLeave }) => (
          <Tabs.Panel key={value} value={value} keepMounted={!resetsOnLeave}>
            <Panel />
          </Tabs.Panel>
        ))}
      </Tabs>
    </Modal>
  );
}
