import { Button, Tooltip } from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconDownload, IconRefresh } from '@tabler/icons-react';

import { canCheckForUpdates, SETUP_UPDATE_NOTICE_POSITION, updateStatusText } from '../../config/updates';
import { useMessages } from '../../i18n';
import { useUpdateStore } from '../../stores/useUpdateStore';
import { notifyError } from '../../utils/notify';

/**
 * Procurar atualização e instalar, num botão só (cabeçalho da configuração inicial): procura, mostra o download e, com a
 * versão pronta, reinicia para instalar. A dica diz a situação; o resultado de uma procura sem versão nova vira um aviso.
 */
export function UpdateButton() {
  const m = useMessages();
  const updates = m.app.updates;
  const status = useUpdateStore((s) => s.status);
  const { check, install } = useUpdateStore.getState();

  const checkNow = async () => {
    try {
      await check();
    } catch (error) {
      notifyError(updates.check, error, SETUP_UPDATE_NOTICE_POSITION);
      return;
    }
    const checked = useUpdateStore.getState().status;
    if (checked.state === 'upToDate' || checked.state === 'error')
      notifications.show({
        color: checked.state === 'error' ? 'yellow' : 'green',
        message: updateStatusText(checked, updates),
        position: SETUP_UPDATE_NOTICE_POSITION,
      });
  };

  if (status.state === 'downloaded')
    return (
      <Tooltip label={updateStatusText(status, updates)} multiline maw={280} withinPortal>
        <Button
          size="sm"
          leftSection={<IconDownload size={16} />}
          onClick={() => install().catch((error) => notifyError(updates.restart, error, SETUP_UPDATE_NOTICE_POSITION))}
          data-testid="setup-update-install"
        >
          {updates.restart}
        </Button>
      </Tooltip>
    );

  const label = status.state === 'downloading' ? updates.downloadingShort(status.percent) : updates.check;
  return (
    <Tooltip label={updateStatusText(status, updates)} multiline maw={280} withinPortal>
      {/* O span deixa a dica aparecer com o botão desligado (fora do app instalado, a atualização não existe). */}
      <span>
        <Button
          size="sm"
          variant="default"
          leftSection={<IconRefresh size={16} />}
          loading={status.state === 'checking'}
          disabled={!canCheckForUpdates(status) && status.state !== 'checking'}
          onClick={() => void checkNow()}
          data-testid="setup-update-check"
          data-state={status.state}
        >
          {label}
        </Button>
      </span>
    </Tooltip>
  );
}
