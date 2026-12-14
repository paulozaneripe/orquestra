import { Alert, Anchor, Badge, Box, Button, Code, Group, Loader, Popover, Stack, Text, Tooltip } from '@mantine/core';
import { useClipboard } from '@mantine/hooks';
import {
  IconAlertCircle,
  IconArrowNarrowRight,
  IconCheck,
  IconCircleCheck,
  IconCopy,
  IconExternalLink,
  IconPencil,
  IconPlayerPlay,
} from '@tabler/icons-react';

import {
  gitlabStatusColor,
  gitlabStatusLabel,
  MERGE_REQUEST_READINESS_COLOR,
  mergeRequestStateOf,
  THREAD_KINDS,
} from '../../config/mergeRequests';
import type { JobAction, MergeRequestOverview, PipelineJob, PipelineSummary, SnapshotBuild } from '../../core/types';
import { useMessages } from '../../i18n';
import { useMergeRequestStore, type MergeRequestsEntry } from '../../stores/useMergeRequestStore';
import { formatShortDate, loadedAtLabel } from '../../utils/dates';
import { mergeRequestKey, pipelineCommandKey } from '../../utils/mergeRequests';
import { notifyError } from '../../utils/notify';
import { TooltipIconButton } from '../atoms/TooltipIconButton';
import { ConversationPanelFrame } from '../molecules/ConversationPanelFrame';
import { MergeRequestActionsMenu } from '../molecules/MergeRequestActionsMenu';
import { PipelineStages } from '../molecules/PipelineStages';
import classes from './MergeRequestsPanel.module.css';

interface MergeRequestsPanelProps {
  conversationId: string;
  entry: MergeRequestsEntry;
}

/** Aba MRs: um cartão por MR das branches da conversa, com threads abertas, a última pipeline em estágios e o snapshot. */
export function MergeRequestsPanel({ conversationId, entry }: MergeRequestsPanelProps) {
  const m = useMessages().panels.mergeRequests;
  const load = useMergeRequestStore((s) => s.load);
  const mergeRequests = entry.result?.mergeRequests ?? [];
  const isPipelineRunning = mergeRequests.some((mr) => mr.pipelineSignal === 'running');

  return (
    <ConversationPanelFrame
      title={m.title}
      subtitle={isPipelineRunning ? m.autoRefresh : loadedAtLabel(entry.loadedAt, m.loading)}
      isLoading={entry.isLoading}
      onRefresh={() => void load(conversationId)}
      testId="merge-requests-panel"
    >
      {entry.error && (
        <Alert color="red" icon={<IconAlertCircle size={16} />}>
          {entry.error}
        </Alert>
      )}
      {entry.result?.errors.map((error) => (
        <Alert key={error} color="orange" icon={<IconAlertCircle size={16} />}>
          {error}
        </Alert>
      ))}
      {!entry.result && entry.isLoading && <Loader size="sm" />}
      {entry.result && mergeRequests.length === 0 && (
        <Text size="sm" c="dimmed">
          {m.empty}
        </Text>
      )}
      {mergeRequests.map((mr) => (
        <MergeRequestCard key={mergeRequestKey(mr)} conversationId={conversationId} mergeRequest={mr} />
      ))}
    </ConversationPanelFrame>
  );
}

interface MergeRequestCardProps {
  conversationId: string;
  mergeRequest: MergeRequestOverview;
}

function MergeRequestCard({ conversationId, mergeRequest: mr }: MergeRequestCardProps) {
  const m = useMessages().panels.mergeRequests;
  const state = mergeRequestStateOf(mr.state);
  const openThreads = THREAD_KINDS.filter(({ key }) => mr.threads[key] > 0);
  const latest = mr.pipelines[0];
  const isOpen = mr.state === 'opened';
  const readinessKey = mr.draft ? 'draft' : 'ready';
  return (
    <Box className={classes.card} data-testid={`merge-request-${mergeRequestKey(mr)}`}>
      <Group justify="space-between" wrap="nowrap" gap="sm">
        <Group gap={8} wrap="nowrap" miw={0}>
          <Text size="xs" c="dimmed" truncate>
            {mr.project} !{mr.iid}
          </Text>
          <Badge size="xs" variant="light" color={state.color}>
            {state.label}
          </Badge>
          {isOpen && (
            <Badge
              size="xs"
              variant="light"
              color={MERGE_REQUEST_READINESS_COLOR[readinessKey]}
              leftSection={mr.draft ? <IconPencil size={10} /> : <IconCircleCheck size={10} />}
              data-testid="merge-request-readiness"
            >
              {m.readiness[readinessKey]}
            </Badge>
          )}
        </Group>
        <Group gap={4} wrap="nowrap">
          {isOpen && <MergeRequestActionsMenu conversationId={conversationId} mergeRequest={mr} />}
          <Tooltip label={m.openInGitLab} openDelay={300}>
            <Anchor href={mr.url} target="_blank" rel="noreferrer" size="xs" className={classes.link} aria-label={m.openInGitLab}>
              <IconExternalLink size={16} />
            </Anchor>
          </Tooltip>
        </Group>
      </Group>
      <Text fw={600} size="sm" mt={4} lineClamp={2}>
        {mr.title}
      </Text>
      <Group gap={6} mt={6} wrap="nowrap" className={classes.branches}>
        <Code className={classes.branch}>{mr.sourceBranch}</Code>
        <IconArrowNarrowRight size={14} className={classes.dimmed} />
        <Code className={classes.branch}>{mr.targetBranch}</Code>
      </Group>
      <Group gap={6} mt={10}>
        {openThreads.length === 0 ? (
          <Text size="xs" c="dimmed">
            {m.noThreads}
          </Text>
        ) : (
          openThreads.map(({ key, color }) => (
            <Badge key={key} size="sm" variant="light" color={color} data-testid={`threads-${key}`}>
              {mr.threads[key]} {m.threadKinds[key]}
            </Badge>
          ))
        )}
      </Group>
      <div className={classes.pipeline}>
        {latest ? (
          <LatestPipeline conversationId={conversationId} mergeRequest={mr} pipeline={latest} />
        ) : (
          <NoPipeline conversationId={conversationId} mergeRequest={mr} />
        )}
      </div>
    </Box>
  );
}

interface LatestPipelineProps {
  conversationId: string;
  mergeRequest: MergeRequestOverview;
  pipeline: PipelineSummary;
}

/** A última pipeline em estágios clicáveis (as anteriores só servem para achar a versão do snapshot, no núcleo). */
function LatestPipeline({ conversationId, mergeRequest: mr, pipeline }: LatestPipelineProps) {
  const m = useMessages().panels.mergeRequests;
  const runJob = useMergeRequestStore((s) => s.runJob);
  const pendingKey = useMergeRequestStore((s) => s.pendingKey);
  const pendingJob = pipeline.stages.flatMap((stage) => stage.jobs).find((job) => pendingKey === pipelineCommandKey(mr, job.id));

  const run = async (job: PipelineJob, action: JobAction) => {
    try {
      await runJob(conversationId, mr, job, action);
    } catch (error) {
      notifyError(m.gitlabError, error);
    }
  };

  return (
    <>
      <Group gap={6} wrap="nowrap" justify="space-between">
        <Group gap={6} wrap="nowrap" miw={0}>
          <Anchor href={pipeline.url} target="_blank" rel="noreferrer" size="xs">
            #{pipeline.id}
          </Anchor>
          <Text size="xs" c="dimmed" truncate>
            {[pipeline.source, pipeline.createdAt && formatShortDate(pipeline.createdAt)].filter(Boolean).join(' · ')}
          </Text>
        </Group>
        <Badge size="sm" variant="light" color={gitlabStatusColor(pipeline.status)} className={classes.pipelineStatus}>
          {gitlabStatusLabel(pipeline.status)}
        </Badge>
      </Group>
      <div className={classes.stagesRow}>
        <PipelineStages stages={pipeline.stages} pendingJobId={pendingJob?.id ?? null} isBusy={pendingKey !== null} onRunJob={run} />
        <SnapshotVersion snapshot={mr.snapshot} />
      </div>
    </>
  );
}

/** MR sem pipeline: aberto, oferece iniciar uma (o segundo clique confirma); fechado ou aceito, só avisa. */
function NoPipeline({ conversationId, mergeRequest: mr }: { conversationId: string; mergeRequest: MergeRequestOverview }) {
  const m = useMessages().panels.mergeRequests;
  const startPipeline = useMergeRequestStore((s) => s.startPipeline);
  const pendingKey = useMergeRequestStore((s) => s.pendingKey);
  if (!mr.canStartPipeline) {
    return (
      <Text size="xs" c="dimmed">
        {m.noPipeline}
      </Text>
    );
  }
  const start = async () => {
    try {
      await startPipeline(conversationId, mr);
    } catch (error) {
      notifyError(m.startPipelineError, error);
    }
  };
  return (
    <Group justify="space-between" wrap="nowrap" gap="sm">
      <Text size="xs" c="dimmed">
        {m.noPipelineYet}
      </Text>
      <Popover position="bottom-end" shadow="md" radius="md" width={280} withinPortal>
        <Popover.Target>
          <Button size="compact-sm" variant="light" leftSection={<IconPlayerPlay size={14} />} data-testid="merge-request-start-pipeline">
            {m.startPipeline}
          </Button>
        </Popover.Target>
        <Popover.Dropdown p="sm">
          <Stack gap={8}>
            <Text size="sm">{m.startPipelineConfirm(mr.project, mr.sourceBranch)}</Text>
            <Group justify="flex-end">
              <Button
                size="compact-sm"
                leftSection={<IconPlayerPlay size={14} />}
                loading={pendingKey === pipelineCommandKey(mr, null)}
                disabled={pendingKey !== null && pendingKey !== pipelineCommandKey(mr, null)}
                onClick={() => void start()}
                data-testid="merge-request-start-pipeline-confirm"
              >
                {m.start}
              </Button>
            </Group>
          </Stack>
        </Popover.Dropdown>
      </Popover>
    </Group>
  );
}

/** Versão publicada do snapshot (pode ser de uma pipeline anterior), copiável, ao lado do trilho. */
function SnapshotVersion({ snapshot }: { snapshot: SnapshotBuild | null }) {
  const messages = useMessages();
  const m = messages.panels.mergeRequests;
  const clipboard = useClipboard({ timeout: 1500 });
  if (!snapshot) return null;
  return (
    <Stack gap={0} className={classes.version} data-testid="snapshot">
      <Text size="xs" c="dimmed">
        {m.snapshotVersion}
      </Text>
      <Group gap={2} wrap="nowrap" justify="flex-end">
        <Text size="sm" ff="monospace" fw={600} truncate c={snapshot.version ? undefined : 'dimmed'}>
          {snapshot.version ?? m.snapshotNotPublished}
        </Text>
        {snapshot.version && (
          <TooltipIconButton
            label={clipboard.copied ? messages.common.actions.copied : m.copyVersion}
            size="md"
            onClick={() => clipboard.copy(snapshot.version)}
            testId="snapshot-copy"
          >
            {clipboard.copied ? <IconCheck size={15} /> : <IconCopy size={15} />}
          </TooltipIconButton>
        )}
      </Group>
    </Stack>
  );
}
