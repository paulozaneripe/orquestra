import { Badge, Text, Tooltip, UnstyledButton } from '@mantine/core';
import { Fragment, useMemo } from 'react';

import type { AgentProfile, OrchestrationQueue, RunOverview } from '../../core/types';
import { resolveQueueAgents, splitAtPublisher } from '../../hooks/useCurrentQueue';
import { useMessages, type Messages } from '../../i18n';
import { formatDuration, formatShortDate } from '../../utils/dates';
import { lastPanelVotes, runAgentsProgress, runOverviewStatus, withAgentsOutsideRequest } from '../../utils/runProgress';
import { formatTokenCount } from '../../utils/tokens';
import { RunAgentCircle } from '../atoms/RunAgentCircle';
import classes from './RunOverviewRow.module.css';

interface RunOverviewRowProps {
  overview: RunOverview;
  /** Nula: a fila foi excluída depois da conversa. */
  queue: OrchestrationQueue | undefined;
  agents: AgentProfile[];
  /** Agora, em milissegundos: a execução andando soma o tempo desde a última atualização. */
  now: number;
  onOpen: () => void;
}

/** Números da conversa numa linha só: fila, voltas, bloqueios, votos do painel, tokens, duração e última atualização. */
function overviewFacts({ run, activity, tokens, elapsedMs, steps }: RunOverview, queueName: string, now: number, m: Messages): string[] {
  const t = m.runs.overview;
  const votes = lastPanelVotes(steps);
  const runningFor = activity === 'running' ? Math.max(0, now - new Date(run.updatedAt).getTime()) : 0;
  return [
    queueName,
    run.developerReturns > 0 ? m.runs.counters.round(run.developerReturns, run.maxDeveloperReturns) : null,
    run.blockerReturns > 0 ? m.runs.counters.blocker(run.blockerReturns, run.maxBlockerReturns) : null,
    votes ? t.panelVotes(votes.approved, votes.rejected) : null,
    tokens > 0 ? t.tokens(formatTokenCount(tokens)) : null,
    formatDuration(elapsedMs + runningFor),
    t.updated(formatShortDate(run.updatedAt, new Date(now))),
  ].filter((fact): fact is string => fact !== null);
}

/** Conversa de fila no painel Acompanhar execuções: clicar abre a conversa. */
export function RunOverviewRow({ overview, queue, agents, now, onOpen }: RunOverviewRowProps) {
  const m = useMessages();
  const { run, steps, title } = overview;
  const publishAgentIds = useMemo(
    () => (queue ? splitAtPublisher(resolveQueueAgents(queue, agents)).publicationAgents.map((agent) => agent.id) : []),
    [queue, agents],
  );
  const progress = useMemo(
    () => withAgentsOutsideRequest(runAgentsProgress(run, steps, publishAgentIds), queue?.agentIds ?? []),
    [run, steps, publishAgentIds, queue, m],
  );
  const status = runOverviewStatus(run, agents);
  const facts = overviewFacts(overview, queue?.name ?? m.runs.deletedQueue, now, m);
  const agentOf = (agentId: string) => agents.find((agent) => agent.id === agentId);

  return (
    <UnstyledButton className={classes.row} onClick={onOpen} data-testid="run-overview-row" data-activity={overview.activity}>
      <div style={{ minWidth: 0 }}>
        <Text size="sm" fw={500} truncate="end" title={title}>
          {title}
        </Text>
        <Text size="xs" c="dimmed" truncate="end" mt={2}>
          {facts.join(' · ')}
        </Text>
      </div>
      <div className={classes.trail} aria-label={m.runs.overview.agentsAria}>
        {progress.map(({ agentId, state, result }, index) => {
          const agent = agentOf(agentId);
          const label = `${agent?.name ?? m.runs.removedAgent}: ${result}`;
          return (
            <Fragment key={`${agentId}-${index}`}>
              {index > 0 && <span className={classes.track} data-reached={state !== 'pending' || undefined} />}
              <Tooltip label={label} openDelay={200}>
                <RunAgentCircle agent={agent} state={state} size={26} aria-label={label} />
              </Tooltip>
            </Fragment>
          );
        })}
      </div>
      <Badge variant="light" tt="none" color={status.color} data-testid="run-overview-status">
        {status.label}
      </Badge>
    </UnstyledButton>
  );
}
