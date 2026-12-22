import { Popover, ScrollArea, Text } from '@mantine/core';
import { IconAlertTriangle, IconChevronDown, IconCpu } from '@tabler/icons-react';
import { useState } from 'react';

import type { AgentProfile } from '../../core/types';
import { useMessages } from '../../i18n';
import { agentsWithoutModel } from '../../utils/agents';
import { ControlButton } from '../atoms/ControlButton';
import { AgentContextRing } from './AgentContextRing';
import { AgentModelTableRow, GlobalModelTableRow } from './AgentModelTableRow';
import { ModelTable, ModelTableFullRow } from './ModelTable';
import { OrchestratorModelRow } from './OrchestratorModelRow';
import classes from './QueueModelsSummary.module.css';

/** Distância mínima do painel às bordas da janela. */
const PANEL_WINDOW_MARGIN_PX = 8;

/**
 * No chat de fila, cada agente usa o seu LLM e esforço: em vez do seletor, a tabela deles (a mesma da aba Agentes), trocados ali
 * mesmo, com o contexto que cada um já ocupou.
 */
export function QueueModelsSummary({ agents }: { agents: AgentProfile[] }) {
  const t = useMessages().runs.models;
  const [opened, setOpened] = useState(false);
  const withoutModel = agentsWithoutModel(agents);

  return (
    <Popover
      opened={opened}
      onChange={setOpened}
      position="top-end"
      width={560}
      shadow="lg"
      radius="md"
      withinPortal
      // Limita a altura ao espaço livre da janela; o que passar rola na lista dos agentes (o LLM global e o Orquestrador ficam fixos em cima).
      middlewares={{ size: { padding: PANEL_WINDOW_MARGIN_PX } }}
    >
      <Popover.Target>
        <ControlButton onClick={() => setOpened((o) => !o)} aria-expanded={opened} testId="queue-models-summary">
          {withoutModel.length > 0 ? <IconAlertTriangle size={15} color="var(--mantine-color-yellow-filled)" /> : <IconCpu size={15} />}
          {t.agentsModels(agents.length)}
          <IconChevronDown size={14} />
        </ControlButton>
      </Popover.Target>
      <Popover.Dropdown p={0} className={classes.dropdown} data-testid="queue-models-list">
        <ModelTable isPanel>
          <GlobalModelTableRow isClearable={false} withinPortal={false} />
          <OrchestratorModelRow withinPortal={false} />
          <ModelTableFullRow>
            <Text size="xs" c="dimmed">
              {t.queueAgents}
            </Text>
          </ModelTableFullRow>
          <ScrollArea
            type="auto"
            scrollbarSize={6}
            classNames={{ root: classes.agentList, viewport: classes.agentListViewport }}
            data-testid="queue-models-scroll"
          >
            {agents.map((agent) => (
              <AgentModelTableRow key={agent.id} agent={agent} nameAside={<AgentContextRing agent={agent} />} withinPortal={false} />
            ))}
          </ScrollArea>
        </ModelTable>
      </Popover.Dropdown>
    </Popover>
  );
}
