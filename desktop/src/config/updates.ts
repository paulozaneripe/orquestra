import type { NotificationData } from '@mantine/notifications';

import type { UpdateStatus } from '../core/updateClient';
import type { Messages } from '../i18n';

/** Texto da situação da atualização automática (aba Sobre das Configurações e botão da configuração inicial). */
export function updateStatusText(status: UpdateStatus, updates: Messages['app']['updates']): string {
  switch (status.state) {
    case 'disabled':
      return updates.disabled;
    case 'idle':
      return updates.idle;
    case 'checking':
      return updates.checking;
    case 'upToDate':
      return updates.upToDate;
    case 'downloading':
      return status.percent > 0 ? updates.downloading(status.version, status.percent) : updates.available(status.version);
    case 'downloaded':
      return updates.downloaded(status.version);
    case 'error':
      return updates.problems[status.problem];
  }
}

/**
 * Canto dos avisos de atualização na configuração inicial: embaixo, longe do botão e do idioma no cabeçalho. Nas demais
 * telas, eles ficam no canto padrão dos avisos.
 */
export const SETUP_UPDATE_NOTICE_POSITION: NotificationData['position'] = 'bottom-right';

/** Dá para procurar de novo: não está procurando, baixando nem com a versão pronta. */
export const canCheckForUpdates = (status: UpdateStatus) =>
  status.state === 'idle' || status.state === 'upToDate' || status.state === 'error';
