import { ActionIcon, Text, Tooltip } from '@mantine/core';
import { IconCpu, IconPencil } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import type { AgentProfile, ModelRef, ModelSource } from '../../core/types';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { agentEditLabel, modelsForSource, sameModelRef } from '../../utils/agents';
import { notifyError } from '../../utils/notify';
import { AgentIcon } from '../atoms/AgentIcon';
import { RemoveIconButton } from '../atoms/RemoveIconButton';
import { AddModelButton, AgentModelSelect, GlobalModelField, useGlobalModelLabel } from './AgentModelFields';
import { ModelTableRow } from './ModelTable';

/** LLM global na tabela: vale para todo agente que usa o global. */
export function GlobalModelTableRow(props: { isClearable?: boolean; withinPortal?: boolean }) {
  const t = useMessages().runs.models;
  return (
    <ModelTableRow
      testId="global-model-row"
      icon={<IconCpu size={16} />}
      name={<Text size="sm">{t.globalModel}</Text>}
      fields={<GlobalModelField {...props} />}
    />
  );
}

interface AgentModelTableRowProps {
  agent: AgentProfile;
  /** O lápis no fim da linha; sem ele, só o LLM se troca aqui. */
  onEdit?: () => void;
  /** Ao lado do nome (o anel do contexto, no painel da fila). */
  nameAside?: ReactNode;
  /** `false` dentro de um painel flutuante (ver `ModelPickerPopover`). */
  withinPortal?: boolean;
  /** O nome do LLM global no campo, onde a linha dele não aparece por perto. */
  showsGlobalName?: boolean;
}

/**
 * Agente na tabela dos LLMs: o global ou um específico, trocado na própria linha e gravado na hora. No Revisor, a primeira linha é o primeiro juiz, e cada juiz extra ganha uma linha embaixo.
 */
export function AgentModelTableRow({ agent, onEdit, nameAside, withinPortal = true, showsGlobalName = false }: AgentModelTableRowProps) {
  const t = useMessages().runs.models;
  const globalModel = useCoreStore((s) => s.globalModel);
  const globalLabel = useGlobalModelLabel();
  const setAgentModelChoice = useCoreStore((s) => s.setAgentModelChoice);

  const isGlobal = agent.usesGlobalModel ?? false;
  const source: ModelSource = isGlobal ? 'global' : 'specific';
  const maxModels = agent.maxModels ?? 1;
  const ownModels = agent.ownModels ?? [];
  const first = isGlobal ? (globalModel ?? undefined) : ownModels[0];
  const extras = isGlobal ? ownModels : ownModels.slice(1);
  const usedModels = first ? [first, ...extras] : extras;

  const save = (nextSource: ModelSource, models: ModelRef[]) =>
    void setAgentModelChoice(agent, nextSource, models).catch((error: unknown) => notifyError(t.changeError(agent.name), error));
  const saveExtras = (next: ModelRef[]) => save(source, !isGlobal && first ? [first, ...next] : next);

  return (
    <ModelTableRow
      testId={`agent-row-${agent.id}`}
      icon={<AgentIcon appearance={agent.appearance} size={20} badgeOutline="var(--o-main-bg)" />}
      name={
        <>
          <Tooltip label={agent.description} openDelay={300} disabled={!agent.description} multiline maw={320}>
            <Text size="sm" truncate="end">
              {agent.name}
            </Text>
          </Tooltip>
          {nameAside}
        </>
      }
      fields={
        <AgentModelSelect
          value={first ? [first] : []}
          onChange={([model]) => model && save('specific', [model, ...extras])}
          ariaLabel={t.modelOf(agent.name)}
          size="compact"
          isClearable={false}
          withinPortal={withinPortal}
          blocked={extras}
          pinnedOption={{
            label: t.sourceGlobal,
            fieldLabel: showsGlobalName && globalLabel ? t.globalNamed(globalLabel) : undefined,
            description: globalLabel ?? t.notDefinedYet,
            isSelected: isGlobal,
            onPick: () => save('global', modelsForSource('global', extras, globalModel, maxModels)),
          }}
        />
      }
      action={
        onEdit && (
          <Tooltip label={agentEditLabel(agent)} openDelay={300}>
            <ActionIcon variant="subtle" color="gray" onClick={onEdit} aria-label={`${agentEditLabel(agent)}: ${agent.name}`}>
              <IconPencil size={16} />
            </ActionIcon>
          </Tooltip>
        )
      }
      footer={
        maxModels > 1 &&
        usedModels.length > 0 &&
        usedModels.length < maxModels && (
          <AddModelButton
            label={t.addJudge}
            blocked={usedModels}
            onPick={(model) => saveExtras([...extras, model])}
            withinPortal={withinPortal}
          />
        )
      }
      extraLines={extras.map((model, index) => ({
        key: `${model.providerId}::${model.model}`,
        fields: (
          <AgentModelSelect
            value={[model]}
            onChange={([next]) => next && saveExtras(extras.map((m, i) => (i === index ? next : m)))}
            ariaLabel={t.modelOf(agent.name)}
            size="compact"
            isClearable={false}
            withinPortal={withinPortal}
            blocked={usedModels.filter((m) => !sameModelRef(m, model))}
          />
        ),
        action: (
          <RemoveIconButton
            label={t.removeJudge}
            ariaLabel={t.removeJudgeAria(index + 2, agent.name)}
            onClick={() => saveExtras(extras.filter((_, i) => i !== index))}
            testId="remove-judge"
          />
        ),
      }))}
    />
  );
}
