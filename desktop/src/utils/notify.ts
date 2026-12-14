import { notifications } from '@mantine/notifications';

import { errorMessage } from './errors';

/** Aviso vermelho com a mensagem de erro (do núcleo ou do app). */
export function notifyError(title: string, error: unknown) {
  notifications.show({ color: 'red', title, message: errorMessage(error) });
}
