import { Button, Group, Progress, Stack, Text } from '@mantine/core';
import { IconDownload, IconRefresh } from '@tabler/icons-react';

import { canCheckForUpdates, updateStatusText } from '../../config/updates';
import { useMessages } from '../../i18n';
import { useUpdateStore } from '../../stores/useUpdateStore';
import { notifyError } from '../../utils/notify';

/** Atualização automática (aba Sobre das Configurações; a versão instalada fica na tabela acima). */
export function UpdateSection() {
  const m = useMessages();
  const status = useUpdateStore((s) => s.status);
  const check = useUpdateStore((s) => s.check);
  const install = useUpdateStore((s) => s.install);
  const canCheck = canCheckForUpdates(status);
  return (
    <Stack gap="xs" data-testid="update-section">
      {/* Sem versão publicada ou sem conexão não é defeito do app: só a falha desconhecida fica em vermelho. */}
      <Text size="sm" c={status.state === 'error' && status.problem === 'failed' ? 'red' : 'dimmed'} data-testid="update-status">
        {updateStatusText(status, m.app.updates)}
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
