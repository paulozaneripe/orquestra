import { Center, Loader, MantineProvider } from '@mantine/core';
import { Notifications } from '@mantine/notifications';
import { useEffect, useMemo } from 'react';

import { ImageContextMenu } from './components/organisms/ImageContextMenu';
import { FindBar } from './components/organisms/FindBar';
import { ShortcutsModal } from './components/organisms/ShortcutsModal';
import { WhatsNewModal } from './components/organisms/WhatsNewModal';
import { ChatPage } from './components/pages/ChatPage';
import { SetupPage } from './components/pages/SetupPage';
import { coreClient } from './core/coreClient';
import { useAppShortcuts } from './hooks/useAppShortcuts';
import { useCoreConnection } from './hooks/useCoreConnection';
import { useUpdateNotice } from './hooks/useUpdateNotice';
import { useWhatsNew } from './hooks/useWhatsNew';
import { useCoreStore } from './stores/useCoreStore';
import { selectShowSetup, useSetupStore } from './stores/useSetupStore';
import { useSettingsStore } from './stores/useSettingsStore';
import { buildCssVariablesResolver, buildMantineTheme } from './theme/buildTheme';
import { findTheme } from './theme/themes';

export function App() {
  const themeId = useSettingsStore((s) => s.themeId);
  const definition = findTheme(themeId);
  const mantineTheme = useMemo(() => buildMantineTheme(definition), [definition]);
  const cssVariablesResolver = useMemo(() => buildCssVariablesResolver(definition), [definition]);

  const showSetup = useSetupStore(selectShowSetup);
  // Até o núcleo informar o estado da configuração, nada é liberado (exceto se ele estiver offline).
  const hasSetupStatus = useSetupStore((s) => s.status !== null);
  const coreStatus = useCoreStore((s) => s.status);
  const isLoadingSetup = !hasSetupStatus && coreStatus !== 'offline';

  useCoreConnection();
  useAppShortcuts();
  useUpdateNotice();
  useWhatsNew();

  // Mantém os botões nativos da janela (titleBarOverlay) com as cores do tema.
  useEffect(() => {
    coreClient.setTitleBarColors(definition.palette.main, definition.palette.text);
  }, [definition]);

  return (
    <MantineProvider theme={mantineTheme} cssVariablesResolver={cssVariablesResolver} forceColorScheme={definition.scheme}>
      <Notifications position="top-right" />
      <ShortcutsModal />
      <FindBar />
      <WhatsNewModal />
      <ImageContextMenu />
      {isLoadingSetup ? (
        <Center h="100%">
          <Loader size="sm" />
        </Center>
      ) : showSetup ? (
        <SetupPage />
      ) : (
        <ChatPage />
      )}
    </MantineProvider>
  );
}
