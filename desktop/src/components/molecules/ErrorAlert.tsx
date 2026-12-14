import { Alert, Text } from '@mantine/core';
import { IconAlertCircle } from '@tabler/icons-react';

/** Alerta vermelho com a mensagem de erro; não renderiza nada sem erro. */
export function ErrorAlert({ error }: { error: string | null }) {
  if (!error) return null;
  return (
    <Alert color="red" variant="light" icon={<IconAlertCircle size={16} />}>
      <Text size="sm">{error}</Text>
    </Alert>
  );
}
