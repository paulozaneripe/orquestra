import { Badge } from '@mantine/core';
import { IconCircleCheck } from '@tabler/icons-react';

import { useMessages } from '../../i18n';

/** Situação de uma conexão no topo do cartão: verde com quem o serviço reconheceu ("Conectado como @ana") ou "Pendente". */
export function ConnectionStatusBadge({ connectedLabel, testId }: { connectedLabel: string | null; testId?: string }) {
  const m = useMessages();
  if (connectedLabel === null) {
    return (
      <Badge color="gray" variant="light" data-testid={testId}>
        {m.settings.connection.pending}
      </Badge>
    );
  }
  return (
    <Badge color="green" variant="light" leftSection={<IconCircleCheck size={12} />} tt="none" data-testid={testId}>
      {connectedLabel}
    </Badge>
  );
}
