import { ActionIcon, Badge, Group, Stack, Text, TextInput, Tooltip } from '@mantine/core';
import { IconAlertTriangle, IconFolderOpen, IconGitBranch } from '@tabler/icons-react';

import { WORK_COPY_STATE_COLOR } from '../../config/orchestration';
import { coreClient } from '../../core/coreClient';
import type { BranchChoice, RunRepository } from '../../core/types';
import { useMessages } from '../../i18n';
import classes from './RunRepositories.module.css';

interface RunRepositoriesProps {
  repositories: RunRepository[];
  /** Plano esperando aprovação: branch e base editáveis (as escolhas vão junto com a aprovação). */
  choices: BranchChoice[] | null;
  onChoiceChange: (choice: BranchChoice) => void;
  isDisabled: boolean;
}

/** Onde o repositório está ou vai estar: a pasta local, o clone ao aprovar ou o aviso de que falta uma pasta raiz. */
function LocationText({ repository }: { repository: RunRepository }) {
  const t = useMessages().runs.repositories;
  if (!repository.localPath)
    return (
      <Group gap={4} wrap="nowrap" c="red" data-testid="repository-without-folder">
        <IconAlertTriangle size={13} style={{ flexShrink: 0 }} />
        <Text size="xs" c="red">
          {t.withoutFolder}
        </Text>
      </Group>
    );
  return (
    <Text size="xs" c="dimmed" truncate="end" title={repository.localPath}>
      {repository.needsClone ? t.willClone(repository.localPath) : repository.localPath}
    </Text>
  );
}

/** Repositórios da execução: no plano, a branch e a base de cada um (editáveis); depois, a cópia isolada de cada um. */
export function RunRepositories({ repositories, choices, onChoiceChange, isDisabled }: RunRepositoriesProps) {
  const m = useMessages();
  const t = m.runs.repositories;
  return (
    <Stack gap={6} mt={8} data-testid="run-repositories">
      {repositories.map((repository, index) => {
        const choice = choices?.[index];
        const state = m.runs.workCopy[repository.copyState];
        const canOpenCopy = repository.workCopy !== null && (repository.copyState === 'open' || repository.copyState === 'keptWithChanges');
        return (
          <div key={repository.project} className={classes.row}>
            <Group justify="space-between" wrap="nowrap" gap="sm">
              <Text size="sm" fw={600} truncate="end">
                {repository.project}
              </Text>
              {!choice && (
                <Group gap={4} wrap="nowrap" style={{ flexShrink: 0 }}>
                  <Tooltip label={state.tooltip} openDelay={300} multiline maw={280}>
                    <Badge size="xs" variant="light" color={WORK_COPY_STATE_COLOR[repository.copyState]} data-testid="work-copy-state">
                      {state.label}
                    </Badge>
                  </Tooltip>
                  {canOpenCopy && (
                    <Tooltip label={t.openCopy} openDelay={300}>
                      <ActionIcon
                        size="sm"
                        variant="subtle"
                        color="gray"
                        onClick={() => void coreClient.openFolder(repository.workCopy ?? '')}
                        aria-label={t.openCopyAria(repository.project)}
                      >
                        <IconFolderOpen size={14} />
                      </ActionIcon>
                    </Tooltip>
                  )}
                </Group>
              )}
            </Group>
            {choice ? (
              <Group gap="xs" mt={4} wrap="nowrap" align="flex-start">
                <TextInput
                  size="xs"
                  className={classes.branch}
                  leftSection={<IconGitBranch size={13} />}
                  value={choice.branch}
                  onChange={(event) => onChoiceChange({ ...choice, branch: event.currentTarget.value })}
                  error={choice.branch.trim() ? undefined : t.branchRequired}
                  disabled={isDisabled}
                  aria-label={t.branchAria(repository.project)}
                  data-testid="repository-branch"
                />
                <TextInput
                  size="xs"
                  className={classes.base}
                  placeholder={t.basePlaceholder}
                  value={choice.baseBranch ?? ''}
                  onChange={(event) => onChoiceChange({ ...choice, baseBranch: event.currentTarget.value || null })}
                  disabled={isDisabled}
                  aria-label={t.baseAria(repository.project)}
                  description={t.baseDescription}
                  inputWrapperOrder={['input', 'description']}
                />
              </Group>
            ) : (
              <Group gap={4} wrap="nowrap" mt={2}>
                <IconGitBranch size={13} style={{ flexShrink: 0 }} />
                <Text size="xs">{repository.branch}</Text>
              </Group>
            )}
            {choice || !repository.workCopy ? (
              <LocationText repository={repository} />
            ) : (
              <Text size="xs" c="dimmed" truncate="end" title={repository.workCopy}>
                {repository.workCopy}
              </Text>
            )}
          </div>
        );
      })}
    </Stack>
  );
}
