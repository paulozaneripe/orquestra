import { Alert, Anchor, Badge, Box, Button, Code, Group, Loader, Popover, Stack, Tabs, Text, Tooltip } from '@mantine/core';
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
  IconRefreshAlert,
} from '@tabler/icons-react';
import { useState } from 'react';

import {
  gitlabStatusColor,
  gitlabStatusLabel,
  isBehindTarget,
  MERGE_REQUEST_READINESS_COLOR,
  mergeRequestHost,
  mergeRequestReference,
  mergeRequestStateOf,
  syncWithTargetRequest,
  THREAD_KINDS,
} from '../../config/mergeRequests';
import type { JobAction, MergeRequestOverview, PipelineJob, PipelineSummary, SnapshotBuild } from '../../core/types';
import { useMessages } from '../../i18n';
import { useMergeRequestStore, type MergeRequestsEntry } from '../../stores/useMergeRequestStore';
import { formatShortDate, loadedAtLabel } from '../../utils/dates';
import {
  defaultMergeRequestFilter,
  MERGE_REQUEST_FILTERS,
  matchesMergeRequestFilter,
  mergeRequestKey,
  openMergeRequestsFirst,
  pipelineCommandKey,
  type MergeRequestFilter,
} from '../../utils/mergeRequests';
import { notifyError } from '../../utils/notify';
import { TooltipIconButton } from '../atoms/TooltipIconButton';
import { ConversationPanelFrame } from '../molecules/ConversationPanelFrame';
import { PILL_TAB_COUNT_CLASS, PILL_TABS_PROPS } from '../molecules/pillTabs';
import { MergeRequestActionsMenu } from '../molecules/MergeRequestActionsMenu';
import { PipelineStages } from '../molecules/PipelineStages';
import classes from './MergeRequestsPanel.module.css';

interface MergeRequestsPanelProps {
  conversationId: string;
  entry: MergeRequestsEntry;
  /** Leva o pedido de manutenção do MR (ex.: sincronizar a branch com a alvo) ao campo do chat, sem enviar. */
  onDraftToChat: (text: string) => void;
}

/** Aba MRs: um cartão por MR das branches da conversa, com threads abertas, a última pipeline em estágios e o snapshot. */
export function MergeRequestsPanel({ conversationId, entry, onDraftToChat }: MergeRequestsPanelProps) {
  const m = useMessages().panels.mergeRequests;
  const load = useMergeRequestStore((s) => s.load);
  const mergeRequests = entry.result?.mergeRequests ?? [];
  const isPipelineRunning = mergeRequests.some((mr) => mr.pipelineSignal === 'running');
  const behindTarget = mergeRequests.filter(isBehindTarget);
  const [chosenFilter, setChosenFilter] = useState<MergeRequestFilter | null>(null);
  const filter = chosenFilter ?? defaultMergeRequestFilter(mergeRequests);
  const shown = openMergeRequestsFirst(mergeRequests.filter((mr) => matchesMergeRequestFilter(mr, filter)));
  const countOf = (option: MergeRequestFilter) => mergeRequests.filter((mr) => matchesMergeRequestFilter(mr, option)).length;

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
      {mergeRequests.length > 0 && (
        <Tabs value={filter} onChange={(value) => value && setChosenFilter(value as MergeRequestFilter)} {...PILL_TABS_PROPS}>
          <Tabs.List>
            {MERGE_REQUEST_FILTERS.map((option) => (
              <Tabs.Tab
                key={option}
                value={option}
                rightSection={<span className={PILL_TAB_COUNT_CLASS}>{countOf(option)}</span>}
                data-testid={`merge-requests-filter-${option}`}
              >
                {m.filters[option]}
              </Tabs.Tab>
            ))}
          </Tabs.List>
        </Tabs>
      )}
      {mergeRequests.length > 0 && shown.length === 0 && (
        <Text size="sm" c="dimmed" ta="center" data-testid="merge-requests-filter-empty">
          {m.filterEmpty[filter]}
        </Text>
      )}
      {/* Mais de um MR atrasado: um pedido só, para sincronizar todos. */}
      {/* Só onde os MRs abertos aparecem: em Mergeados não há o que sincronizar. */}
      {filter !== 'done' && behindTarget.length > 1 && (
        <Tooltip label={m.syncAllWithTargetHint} openDelay={300}>
          <Button
            variant="light"
            color="orange"
            size="xs"
            leftSection={<IconRefreshAlert size={14} />}
            w="fit-content"
            onClick={() => onDraftToChat(syncWithTargetRequest(behindTarget))}
            data-testid="merge-requests-sync-all"
          >
            {m.syncAllWithTarget(behindTarget.length)}
          </Button>
        </Tooltip>
      )}
      {shown.map((mr) => (
        <MergeRequestCard key={mergeRequestKey(mr)} conversationId={conversationId} mergeRequest={mr} onDraftToChat={onDraftToChat} />
      ))}
    </ConversationPanelFrame>
  );
}

interface MergeRequestCardProps {
  conversationId: string;
  mergeRequest: MergeRequestOverview;
  onDraftToChat: (text: string) => void;
}

function MergeRequestCard({ conversationId, mergeRequest: mr, onDraftToChat }: MergeRequestCardProps) {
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
            {mr.project} {mergeRequestReference(mr)}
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
          <Tooltip label={m.openIn(mergeRequestHost(mr))} openDelay={300}>
            <Anchor
              href={mr.url}
              target="_blank"
              rel="noreferrer"
              size="xs"
              className={classes.link}
              aria-label={m.openIn(mergeRequestHost(mr))}
            >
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
      {isBehindTarget(mr) && (
        <Group gap={8} mt={8} wrap="nowrap" data-testid="merge-request-behind-target">
          <Tooltip label={m.behindTargetHint} openDelay={300}>
            {/* Sem caixa alta: o nome da branch fica como é. */}
            <Badge size="sm" variant="light" color="orange" tt="none" leftSection={<IconRefreshAlert size={12} />}>
              {m.behindTarget(mr.behindTargetCommits ?? 0, mr.targetBranch)}
            </Badge>
          </Tooltip>
          <Button
            variant="subtle"
            size="compact-xs"
            onClick={() => onDraftToChat(syncWithTargetRequest([mr]))}
            data-testid="merge-request-sync"
          >
            {m.syncWithTarget}
          </Button>
        </Group>
      )}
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
      notifyError(m.hostError(mergeRequestHost(mr)), error);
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
        <PipelineStages
          stages={pipeline.stages}
          host={mergeRequestHost(mr)}
          pendingJobId={pendingJob?.id ?? null}
          isBusy={pendingKey !== null}
          onRunJob={run}
        />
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
