import { Button, Group, Progress, Stack, Text } from '@mantine/core';
import { IconDownload, IconRefresh } from '@tabler/icons-react';

import type { UpdateStatus } from '../../core/updateClient';
import { useMessages, type Messages } from '../../i18n';
import { useUpdateStore } from '../../stores/useUpdateStore';
import { notifyError } from '../../utils/notify';

function statusText(status: UpdateStatus, updates: Messages['app']['updates']): string {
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

/** Atualização automática (aba Sobre das Configurações; a versão instalada fica na tabela acima). */
export function UpdateSection() {
  const m = useMessages();
  const status = useUpdateStore((s) => s.status);
  const check = useUpdateStore((s) => s.check);
  const install = useUpdateStore((s) => s.install);
  const canCheck = status.state === 'idle' || status.state === 'upToDate' || status.state === 'error';
  return (
    <Stack gap="xs" data-testid="update-section">
      {/* Sem versão publicada ou sem conexão não é defeito do app: só a falha desconhecida fica em vermelho. */}
      <Text size="sm" c={status.state === 'error' && status.problem === 'failed' ? 'red' : 'dimmed'} data-testid="update-status">
        {statusText(status, m.app.updates)}
      </Text>
      {status.state === 'downloading' && <Progress value={status.percent} size="sm" maw={320} animated />}
      <Group>
        {status.state === 'downloaded' ? (
          <Button
            leftSection={<IconDownload size={16} />}
            onClick={() => install().catch((e) => notifyError(m.app.updates.restart, e))}
            data-testid="update-install"
          >
            {m.app.updates.restart}
          </Button>
        ) : (
          status.state !== 'disabled' && (
            <Button
              variant="default"
              leftSection={<IconRefresh size={16} />}
              loading={status.state === 'checking'}
              disabled={!canCheck && status.state !== 'checking'}
              onClick={() => check().catch((e) => notifyError(m.app.updates.check, e))}
              data-testid="update-check"
            >
              {m.app.updates.check}
            </Button>
          )
        )}
      </Group>
    </Stack>
  );
}
