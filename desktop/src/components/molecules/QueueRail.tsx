import { Badge, Group, Popover, Stack, Text, Tooltip, UnstyledButton } from '@mantine/core';
import { IconChevronLeft, IconChevronRight, IconRobotOff } from '@tabler/icons-react';
import { Fragment, useMemo, useState } from 'react';

import { RUN_AGENT_STATE_COLOR, RUN_STATUS_COLOR, runStatusLabel } from '../../config/orchestration';
import type { AgentProfile, Message, Run } from '../../core/types';
import { useMessages } from '../../i18n';
import { runAgentsProgress, runStatusText, withAgentsOutsideRequest } from '../../utils/runProgress';
import { AgentIcon } from '../atoms/AgentIcon';
import { RunAgentCircle } from '../atoms/RunAgentCircle';
import { RunRepositories } from './RunRepositories';
import classes from './QueueRail.module.css';

interface QueueRailProps {
  run: Run;
  agents: AgentProfile[];
  messages: Message[];
  /** Nome da fila da conversa; nulo se ela foi excluída. */
  queueName: string | null;
  /** Agentes da fila que só atuam ao publicar: aparecem no fim, esperando, enquanto o pedido anda. */
  publishAgentIds: string[];
  /** Todos os agentes da fila, na ordem: os que ficaram fora do pedido aparecem apagados entre os outros. */
  queueAgentIds: string[];
}

/** Volta ao Desenvolvedor em andamento, ex.: "1/2" (só depois da primeira). */
function RoundPill({ run }: { run: Run }) {
  const m = useMessages();
  if (run.developerReturns === 0) return null;
  return (
    <Tooltip label={m.runs.queueRail.roundTooltip} openDelay={300}>
      <span className={classes.round} data-testid="queue-rail-round">
        {run.developerReturns}/{run.maxDeveloperReturns}
      </span>
    </Tooltip>
  );
}

/**
 * Fila da conversa na vertical, à esquerda: os agentes em círculos ligados por um trilho, com a borda dizendo como cada um
 * está (verde concluiu, vermelha reprovou ou falhou, arco azul atuando, tracejada parado, esmaecido ainda não chegou). O
 * botão do fim abre o painel com os nomes, o resultado de cada um e os repositórios.
 */
export function QueueRail({ run, agents, messages, queueName, publishAgentIds, queueAgentIds }: QueueRailProps) {
  const m = useMessages();
  const [isPanelOpen, setIsPanelOpen] = useState(false);
  const progress = useMemo(
    () => withAgentsOutsideRequest(runAgentsProgress(run, messages, publishAgentIds), queueAgentIds),
    [run, messages, publishAgentIds, queueAgentIds, m],
  );
  const statusText = runStatusText(run, agents, runStatusLabel(run.status));
  const agentOf = (agentId: string) => agents.find((a) => a.id === agentId);

  return (
    <nav className={classes.rail} aria-label={m.runs.queueRail.ariaLabel} data-testid="queue-rail" data-status={run.status}>
      <RoundPill run={run} />
      <div className={classes.agents}>
        {progress.map(({ agentId, state, result }, index) => {
          const agent = agentOf(agentId);
          const name = agent?.name ?? m.runs.removedAgent;
          return (
            <Fragment key={`${agentId}-${index}`}>
              {/* O trilho até quem ainda não chegou (ou ficou fora do pedido) fica apagado. */}
              {index > 0 && <span className={classes.track} data-reached={(state !== 'pending' && state !== 'outside') || undefined} />}
              <Tooltip label={`${name}: ${result}`} position="right" openDelay={200}>
                <RunAgentCircle
                  agent={agent}
                  state={state}
                  size={36}
                  data-testid={`queue-rail-agent-${agentId}`}
                  aria-label={`${name}: ${result}`}
                />
              </Tooltip>
            </Fragment>
          );
        })}
      </div>
      <Popover opened={isPanelOpen} onChange={setIsPanelOpen} position="right" offset={14} width={380} shadow="lg" radius="lg" withinPortal>
        <Popover.Target>
          <UnstyledButton
            className={classes.expand}
            data-open={isPanelOpen || undefined}
            onClick={() => setIsPanelOpen((open) => !open)}
            aria-expanded={isPanelOpen}
            aria-label={isPanelOpen ? m.runs.queueRail.closeDetails : m.runs.queueRail.openDetails}
            data-testid="queue-rail-expand"
          >
            {isPanelOpen ? <IconChevronLeft size={16} /> : <IconChevronRight size={16} />}
          </UnstyledButton>
        </Popover.Target>
        <Popover.Dropdown p="sm" className={classes.panel} data-testid="queue-rail-panel">
          <Group justify="space-between" wrap="nowrap" gap="xs">
            <Text size="sm" fw={600} truncate="end">
              {queueName ?? m.runs.deletedQueue}
            </Text>
            <RoundPill run={run} />
          </Group>
          <Group gap={6} mt={6}>
            <Badge size="sm" variant="light" tt="none" color={RUN_STATUS_COLOR[run.status]} data-testid="run-status">
              {statusText}
            </Badge>
            {run.blockerReturns > 0 && (
              <Tooltip label={m.runs.queueRail.blockersTooltip} openDelay={300}>
                <Badge size="sm" variant="light" tt="none" color="orange" data-testid="run-blockers">
                  {m.runs.counters.blocker(run.blockerReturns, run.maxBlockerReturns)}
                </Badge>
              </Tooltip>
            )}
          </Group>
          <Stack gap={6} mt="sm">
            {progress.map(({ agentId, state, result }, index) => {
              const agent = agentOf(agentId);
              return (
                <Group key={`${agentId}-${index}`} gap={8} wrap="nowrap">
                  {agent ? <AgentIcon appearance={agent.appearance} size={20} /> : <IconRobotOff size={18} />}
                  <Text size="sm" truncate="end" style={{ flex: 1, minWidth: 0 }}>
                    {agent?.name ?? m.runs.removedAgent}
                  </Text>
                  <Text size="xs" c={RUN_AGENT_STATE_COLOR[state]} style={{ flexShrink: 0 }}>
                    {result}
                  </Text>
                </Group>
              );
            })}
          </Stack>
          {run.repositories.length > 0 && (
            <RunRepositories repositories={run.repositories} choices={null} onChoiceChange={() => undefined} isDisabled />
          )}
        </Popover.Dropdown>
      </Popover>
    </nav>
  );
}
