import { notifications, type NotificationData } from '@mantine/notifications';

import { errorMessage } from './errors';

/** Aviso vermelho com a mensagem de erro (do núcleo ou do app); sem `position`, no canto padrão dos avisos. */
export function notifyError(title: string, error: unknown, position?: NotificationData['position']) {
  notifications.show({ color: 'red', title, message: errorMessage(error), position });
}
