import { Group, Stack, Text } from '@mantine/core';
import { IconGitBranch } from '@tabler/icons-react';
import { useMemo } from 'react';

import { useMessages } from '../../../i18n';
import { RichBlockFrame } from './RichBlockFrame';

interface PlannedRepository {
  project: string;
  branch: string;
  base?: string | null;
}

/** Lê o bloco como o núcleo lê (lista ou objeto só); null quando não é o formato esperado. */
function parseRepositories(code: string): PlannedRepository[] | null {
  try {
    const parsed: unknown = JSON.parse(code);
    const items = Array.isArray(parsed) ? parsed : [parsed];
    const isValid = items.every((item) => typeof item?.project === 'string' && typeof item?.branch === 'string');
    return isValid ? (items as PlannedRepository[]) : null;
  } catch {
    return null;
  }
}

/** Repositórios que o Planejador escolheu no plano. A escolha vale pelo cartão do plano, acima do campo de mensagem. */
export function RepositoriesBlock({ code }: { code: string }) {
  const t = useMessages().richContent.repositories;
  const repositories = useMemo(() => parseRepositories(code), [code]);

  return (
    <RichBlockFrame label={t.label} code={code} error={repositories ? null : t.invalidJson}>
      <Stack gap={4} p="sm" data-testid="repositories-block">
        {repositories?.map((repository) => (
          <Group key={repository.project} gap={6} wrap="nowrap">
            <Text size="sm" fw={600}>
              {repository.project}
            </Text>
            <IconGitBranch size={14} style={{ flexShrink: 0 }} />
            <Text size="sm">{repository.branch}</Text>
            {repository.base && (
              <Text size="xs" c="dimmed">
                {t.fromBase(repository.base)}
              </Text>
            )}
          </Group>
        ))}
      </Stack>
    </RichBlockFrame>
  );
}
