import { notifications } from '@mantine/notifications';
import { createElement, useEffect, useRef } from 'react';

import { SETUP_UPDATE_NOTICE_POSITION } from '../config/updates';
import { messages } from '../i18n';
import { selectShowSetup, useSetupStore } from '../stores/useSetupStore';
import { useUpdateStore } from '../stores/useUpdateStore';
import { UpdateReadyNotice } from '../components/molecules/UpdateReadyNotice';

const NOTICE_ID = 'update-ready';

/** Acompanha a atualização automática e avisa uma vez por versão quando ela está pronta para entrar. */
export function useUpdateNotice() {
  const status = useUpdateStore((s) => s.status);
  const announcedVersion = useRef<string | null>(null);

  useEffect(() => useUpdateStore.getState().watch(), []);

  useEffect(() => {
    if (status.state !== 'downloaded' || announcedVersion.current === status.version) return;
    announcedVersion.current = status.version;
    notifications.show({
      id: NOTICE_ID,
      title: messages().app.updates.readyTitle(status.version),
      message: createElement(UpdateReadyNotice, { onLater: () => notifications.hide(NOTICE_ID) }),
      autoClose: false,
      withCloseButton: true,
      // Na configuração inicial, no canto dos avisos de atualização dela.
      position: selectShowSetup(useSetupStore.getState()) ? SETUP_UPDATE_NOTICE_POSITION : undefined,
    });
  }, [status]);
}
