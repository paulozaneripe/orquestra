import { Button, Group, Stack, Text } from '@mantine/core';

import { useMessages } from '../../i18n';
import { useUpdateStore } from '../../stores/useUpdateStore';
import { notifyError } from '../../utils/notify';

/** Corpo do aviso "versão nova pronta": reiniciar agora ou deixar para quando o app fechar. */
export function UpdateReadyNotice({ onLater }: { onLater: () => void }) {
  const m = useMessages();
  const install = useUpdateStore((s) => s.install);
  return (
    <Stack gap="xs" data-testid="update-ready-notice">
      <Text size="sm">{m.app.updates.readyMessage}</Text>
      <Group gap="xs">
        <Button size="xs" onClick={() => install().catch((e) => notifyError(m.app.updates.restart, e))}>
          {m.app.updates.restart}
        </Button>
        <Button size="xs" variant="default" onClick={onLater}>
          {m.app.updates.later}
        </Button>
      </Group>
    </Stack>
  );
}
