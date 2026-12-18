import { Badge, Button, Group, Popover, Stack, Text, UnstyledButton } from '@mantine/core';
import {
  IconAlertTriangle,
  IconBan,
  IconCheck,
  IconChevronsRight,
  IconCircleDashed,
  IconClock,
  IconLoader2,
  IconPackage,
  IconPlayerPlay,
  IconPlayerStop,
  IconRefresh,
  IconX,
  type Icon,
} from '@tabler/icons-react';
import { Fragment, type CSSProperties } from 'react';

import { gitlabStatusColor, gitlabStatusLabel } from '../../config/mergeRequests';
import type { JobAction, PipelineJob, PipelineStage } from '../../core/types';
import { useMessages } from '../../i18n';
import classes from './PipelineStages.module.css';

/** Ícone de cada estado do GitLab no círculo; o que não está aqui (criado, esperando) fica tracejado. */
const STATUS_ICON: Record<string, Icon> = {
  success: IconCheck,
  success_with_warnings: IconAlertTriangle,
  failed: IconX,
  running: IconLoader2,
  pending: IconClock,
  manual: IconPlayerPlay,
  canceled: IconBan,
  skipped: IconChevronsRight,
};

const ACTION_ICON: Record<JobAction, Icon> = { play: IconPlayerPlay, retry: IconRefresh, cancel: IconPlayerStop };

/** O snapshot terminado mostra o pacote; enquanto espera, roda ou falha, o estado manda. */
const stageIcon = (stage: PipelineStage): Icon =>
  stage.hasSnapshot && stage.status === 'success' ? IconPackage : (STATUS_ICON[stage.status] ?? IconCircleDashed);

interface PipelineStagesProps {
  stages: PipelineStage[];
  /** GitLab ou GitHub, onde os jobs rodam. */
  host: string;
  /** Job com comando esperando o host. */
  pendingJobId: number | null;
  /** Outro comando em andamento: os botões esperam. */
  isBusy: boolean;
  onRunJob: (job: PipelineJob, action: JobAction) => void;
}

/**
 * Pipeline como no GitLab: um círculo por estágio, ligados por um trilho, com o nome embaixo. O estágio do snapshot é
 * maior, com anel. O clique abre o menu do estágio: os jobs, o estado de cada um e a ação que cabe (rodar, rodar de novo
 * ou cancelar), que só roda no segundo clique.
 */
export function PipelineStages({ stages, host, pendingJobId, isBusy, onRunJob }: PipelineStagesProps) {
  return (
    <div className={classes.trail} data-testid="pipeline-stages">
      {stages.map((stage, index) => {
        const StageIcon = stageIcon(stage);
        return (
          <Fragment key={stage.name}>
            {index > 0 && <span className={classes.connector} />}
            <Popover position="bottom" shadow="md" radius="md" width={300} withinPortal>
              <Popover.Target>
                <UnstyledButton
                  className={classes.node}
                  aria-label={`${stage.name}: ${gitlabStatusLabel(stage.status)}`}
                  data-testid={`pipeline-stage-${stage.name}`}
                >
                  <span className={classes.slot}>
                    <span
                      className={classes.circle}
                      data-status={stage.status}
                      data-snapshot={stage.hasSnapshot || undefined}
                      style={{ '--stage-color': `var(--mantine-color-${gitlabStatusColor(stage.status)}-filled)` } as CSSProperties}
                    >
                      <StageIcon size={stage.hasSnapshot ? 18 : 14} stroke={2.2} />
                    </span>
                  </span>
                  <span className={classes.name}>{stage.name}</span>
                </UnstyledButton>
              </Popover.Target>
              <Popover.Dropdown p="sm" data-testid={`pipeline-stage-menu-${stage.name}`}>
                <StageMenu stage={stage} host={host} pendingJobId={pendingJobId} isBusy={isBusy} onRunJob={onRunJob} />
              </Popover.Dropdown>
            </Popover>
          </Fragment>
        );
      })}
    </div>
  );
}

function StageMenu({ stage, host, pendingJobId, isBusy, onRunJob }: Omit<PipelineStagesProps, 'stages'> & { stage: PipelineStage }) {
  const m = useMessages().panels.pipeline;
  const hasActions = stage.jobs.some((job) => job.action);
  return (
    <Stack gap={8}>
      <Group gap={6} justify="space-between" wrap="nowrap">
        <Text size="xs" c="dimmed">
          {m.stage} <b>{stage.name}</b>
        </Text>
        <Badge size="xs" variant="light" color={gitlabStatusColor(stage.status)}>
          {gitlabStatusLabel(stage.status)}
        </Badge>
      </Group>
      {stage.jobs.map((job) => {
        const { action } = job;
        const ActionIcon = action ? ACTION_ICON[action] : null;
        return (
          <Group key={job.id} gap={8} wrap="nowrap" data-testid={`pipeline-job-${job.id}`}>
            <Stack gap={0} miw={0} style={{ flex: 1 }}>
              <Text size="sm" truncate>
                {job.name}
              </Text>
              <Text size="xs" c={gitlabStatusColor(job.status)}>
                {gitlabStatusLabel(job.status)}
              </Text>
            </Stack>
            {action && ActionIcon && (
              <Button
                size="compact-xs"
                variant="light"
                color={action === 'cancel' ? 'red' : undefined}
                leftSection={<ActionIcon size={13} />}
                loading={pendingJobId === job.id}
                disabled={isBusy && pendingJobId !== job.id}
                onClick={() => onRunJob(job, action)}
                data-testid={`pipeline-job-${action}-${job.id}`}
              >
                {m.jobActions[action]}
              </Button>
            )}
          </Group>
        );
      })}
      <Text size="xs" c="dimmed">
        {hasActions ? m.runsWithToken(host) : m.readOnly}
      </Text>
    </Stack>
  );
}
