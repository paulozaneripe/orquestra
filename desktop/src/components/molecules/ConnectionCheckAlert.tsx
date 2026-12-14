import { Alert, Text } from '@mantine/core';
import { IconAlertCircle, IconCircleCheck } from '@tabler/icons-react';

import type { ConnectionCheck } from '../../core/types';

/** Resultado de um "Testar conexão" (SSH do GitLab, integrações, provedores de LLM): verde quando deu certo, vermelho com
 * o motivo. */
export function ConnectionCheckAlert({ check, testId }: { check: ConnectionCheck; testId?: string }) {
  return (
    <Alert
      color={check.ok ? 'green' : 'red'}
      variant="light"
      p="xs"
      icon={check.ok ? <IconCircleCheck size={16} /> : <IconAlertCircle size={16} />}
      data-testid={testId}
    >
      <Text size="xs">{check.message}</Text>
    </Alert>
  );
}
