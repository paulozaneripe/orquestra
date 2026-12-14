import { Divider, Group, Popover, ScrollArea, SegmentedControl, Stack, Text } from '@mantine/core';
import { IconAlertTriangle, IconChevronDown, IconCpu } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';

import { effectiveEffort, effortTextColor } from '../../config/chatSettings';
import type { AgentProfile, ModelRef, ModelSource, ProviderInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { selectActiveMessages, useChatStore } from '../../stores/useChatStore';
import { findProvider, useCoreStore } from '../../stores/useCoreStore';
import { agentsWithoutModel, modelsForSource, sameModelRef } from '../../utils/agents';
import { notifyError } from '../../utils/notify';
import { AgentIcon } from '../atoms/AgentIcon';
import { ControlButton } from '../atoms/ControlButton';
import { EffortName } from '../atoms/EffortName';
import { RemoveIconButton } from '../atoms/RemoveIconButton';
import { AddModelButton, AgentModelSelect } from './AgentModelFields';
import { ContextRing } from './ContextRing';
import classes from './QueueModelsSummary.module.css';

interface QueueModelsSummaryProps {
  agents: AgentProfile[];
  providers: ProviderInfo[];
}

/** Distância mínima do painel às bordas da janela. */
const PANEL_WINDOW_MARGIN_PX = 8;

/** Contexto que o agente ocupou com este modelo na última resposta desta conversa. */
function useUsedTokens(agentId: string, model: ModelRef | undefined): number | null {
  // Do fim para o começo: a última resposta do agente com este modelo costuma estar perto do fim.
  return useChatStore((s) => {
    const messages = selectActiveMessages(s);
    for (let i = messages.length - 1; i >= 0; i--) {
      const m = messages[i];
      if (model && m.agentId === agentId && m.providerId === model.providerId && m.model === model.model && m.contextTokens != null)
        return m.contextTokens;
    }
    return null;
  });
}

const findModelInfo = (providers: ProviderInfo[], model: ModelRef | undefined) =>
  model && findProvider(providers, model.providerId)?.models.find((m) => m.id === model.model);

/** Modelo do agente em texto, com o esforço na cor do calor (o LLM global, que se troca no rodapé). */
function ModelSummaryText({ model, providers }: { model: ModelRef; providers: ProviderInfo[] }) {
  const info = findModelInfo(providers, model);
  const effortScale = useCoreStore((s) => s.effortScale);
  const applied = effectiveEffort(model.effort, info?.effortLevels ?? [], effortScale);
  return (
    <Text size="xs" c="dimmed" truncate="end" style={{ flex: 1, minWidth: 0 }}>
      {info?.name ?? model.model}
      {applied && (
        <>
          {' · '}
          <EffortName effort={applied} scale={effortScale} color={effortTextColor(applied, effortScale)} />
        </>
      )}
    </Text>
  );
}

/** Campos compactos de LLM e esforço, trocados ali mesmo. */
function ModelFields({
  agent,
  model,
  onChange,
  blocked,
  isDisabled,
}: {
  agent: AgentProfile;
  model: ModelRef | undefined;
  onChange: (model: ModelRef) => void;
  blocked?: ModelRef[];
  isDisabled?: boolean;
}) {
  const m = useMessages();
  return (
    <AgentModelSelect
      value={model ? [model] : []}
      onChange={(models) => models[0] && onChange(models[0])}
      ariaLabel={m.runs.models.modelOf(agent.name)}
      size="compact"
      isClearable={false}
      withinPortal={false}
      blocked={blocked}
      isDisabled={isDisabled}
    />
  );
}

interface ModelLineProps {
  agent: AgentProfile;
  providers: ProviderInfo[];
  /** Modelo da linha, para o anel do contexto. */
  model: ModelRef | undefined;
  /** O switch de onde vem o LLM; nulo nas linhas seguintes do painel de juízes (a coluna fica vazia, alinhada). */
  sourceSwitch: ReactNode;
  /** Remover o juiz. */
  action?: ReactNode;
  children: ReactNode;
}

/**
 * Uma linha de LLM, em colunas iguais em todo o painel: campos (ou o texto) à esquerda, o switch à direita, depois o
 * anel do contexto e a ação da linha.
 */
function ModelLine({ agent, providers, model, sourceSwitch, action, children }: ModelLineProps) {
  const usedTokens = useUsedTokens(agent.id, model);
  return (
    <Group gap={6} wrap="nowrap">
      <Group gap={6} wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
        {children}
      </Group>
      <div className={classes.sourceSlot}>{sourceSwitch}</div>
      <div className={classes.ring}>
        <ContextRing usedTokens={usedTokens} contextWindow={findModelInfo(providers, model)?.contextWindow ?? null} />
      </div>
      <div className={classes.actionSlot}>{action}</div>
    </Group>
  );
}

interface AgentModelsRowProps {
  agent: AgentProfile;
  providers: ProviderInfo[];
}

/** Ícone e nome do agente, com as linhas de LLM embaixo. */
function AgentRowFrame({ agent, children }: { agent: AgentProfile; children: ReactNode }) {
  return (
    <Group gap={8} wrap="nowrap" align="flex-start" px={4} py={4} data-testid={`queue-models-agent-${agent.id}`}>
      <div className={classes.avatar}>
        <AgentIcon appearance={agent.appearance} size={18} badgeOutline="var(--o-surface-hover)" />
      </div>
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text size="13px" lh="18px" truncate="end">
          {agent.name}
        </Text>
        <Stack gap={4}>{children}</Stack>
      </div>
    </Group>
  );
}

/** Troca de onde vem o LLM do agente (global ou específico), gravada na hora. */
function useAgentModelChoice(agent: AgentProfile) {
  const t = useMessages().runs.models;
  const globalModel = useCoreStore((s) => s.globalModel);
  const setAgentModelChoice = useCoreStore((s) => s.setAgentModelChoice);
  const source: ModelSource = agent.usesGlobalModel ? 'global' : 'specific';
  const maxModels = agent.maxModels ?? 1;
  const ownModels = agent.ownModels ?? [];
  const save = (nextSource: ModelSource, models: ModelRef[]) =>
    void setAgentModelChoice(agent, nextSource, models).catch((error: unknown) => notifyError(t.changeError(agent.name), error));
  const changeSource = (next: ModelSource) => save(next, modelsForSource(next, ownModels, globalModel, maxModels));
  const sourceSwitch = (
    <SegmentedControl
      size="xs"
      radius="xl"
      fullWidth
      value={source}
      onChange={(value) => changeSource(value as ModelSource)}
      data={[
        { value: 'global', label: t.sourceGlobal },
        { value: 'specific', label: t.sourceSpecific },
      ]}
      classNames={{ root: classes.source, indicator: classes.sourceIndicator, label: classes.sourceLabel }}
      aria-label={t.sourceOf(agent.name)}
      data-testid={`queue-models-source-${agent.id}`}
    />
  );
  return { globalModel, source, maxModels, ownModels, save, sourceSwitch };
}

function MissingModelText({ agent }: { agent: AgentProfile }) {
  const t = useMessages().runs.models;
  return (
    <Text size="xs" c="yellow" truncate="end" style={{ flex: 1, minWidth: 0 }}>
      {agent.usesGlobalModel ? t.globalMissingNoReply : t.missingNoReply}
    </Text>
  );
}

/** Agente de um LLM só: o LLM global em texto, ou os campos do específico; o switch à direita. */
function SingleModelRow({ agent, providers }: AgentModelsRowProps) {
  const { source, ownModels, save, sourceSwitch } = useAgentModelChoice(agent);
  const model = agent.models[0];
  return (
    <AgentRowFrame agent={agent}>
      <ModelLine agent={agent} providers={providers} model={model} sourceSwitch={sourceSwitch}>
        {source === 'specific' ? (
          <ModelFields agent={agent} model={ownModels[0]} onChange={(next) => save('specific', [next])} />
        ) : model ? (
          <ModelSummaryText model={model} providers={providers} />
        ) : (
          <MissingModelText agent={agent} />
        )}
      </ModelLine>
    </AgentRowFrame>
  );
}

/**
 * Painel de juízes do Revisor: um juiz por linha, com LLM, esforço e remover; o switch fica na linha do primeiro. No
 * global, o primeiro juiz é o LLM global, em texto e fixo (troca no rodapé), e os extras vêm embaixo dele.
 */
function JudgePanelRow({ agent, providers }: AgentModelsRowProps) {
  const t = useMessages().runs.models;
  const { globalModel, source, maxModels, ownModels, save, sourceSwitch } = useAgentModelChoice(agent);
  const isGlobal = source === 'global';
  const fixedJudge = isGlobal ? globalModel : null;
  const maxOwnJudges = isGlobal ? maxModels - 1 : maxModels;
  const usedModels = fixedJudge ? [fixedJudge, ...ownModels] : ownModels;
  const replaceJudge = (index: number, model: ModelRef) =>
    save(
      source,
      ownModels.map((m, i) => (i === index ? model : m)),
    );
  const removeJudge = (index: number) =>
    save(
      source,
      ownModels.filter((_, i) => i !== index),
    );
  // A linha de cima leva o switch: no global, o LLM global (fixo, ou o aviso de que falta); no específico, o primeiro dos
  // próprios, que sai como os outros (como no editor do agente); sem nenhum, o aviso de que falta LLM.
  const isFirstLine = (index: number) => !isGlobal && index === 0;
  const hasNoJudge = !isGlobal && ownModels.length === 0;

  return (
    <AgentRowFrame agent={agent}>
      {isGlobal && (
        <ModelLine agent={agent} providers={providers} model={globalModel ?? undefined} sourceSwitch={sourceSwitch}>
          {globalModel ? <ModelSummaryText model={globalModel} providers={providers} /> : <MissingModelText agent={agent} />}
        </ModelLine>
      )}
      {hasNoJudge && (
        <ModelLine agent={agent} providers={providers} model={undefined} sourceSwitch={sourceSwitch}>
          <MissingModelText agent={agent} />
        </ModelLine>
      )}
      {ownModels.map((model, index) => (
        <ModelLine
          key={`${model.providerId}::${model.model}`}
          agent={agent}
          providers={providers}
          model={model}
          sourceSwitch={isFirstLine(index) ? sourceSwitch : null}
          action={
            <RemoveIconButton
              label={t.removeJudge}
              ariaLabel={t.removeJudgeAria(index + 1, agent.name)}
              onClick={() => removeJudge(index)}
              testId="remove-judge"
            />
          }
        >
          <ModelFields
            agent={agent}
            model={model}
            onChange={(next) => replaceJudge(index, next)}
            blocked={usedModels.filter((m) => !sameModelRef(m, model))}
          />
        </ModelLine>
      ))}
      {ownModels.length < maxOwnJudges && (
        <div>
          <AddModelButton
            label={t.judge}
            blocked={usedModels}
            withinPortal={false}
            onPick={(model) => save(source, [...ownModels, model])}
          />
        </div>
      )}
    </AgentRowFrame>
  );
}

/** Um agente da fila: ícone, nome, de onde vem o LLM (global ou específico) e os modelos com que atua. */
export function AgentModelsRow(props: AgentModelsRowProps) {
  return (props.agent.maxModels ?? 1) > 1 ? <JudgePanelRow {...props} /> : <SingleModelRow {...props} />;
}

/** LLM e esforço globais, trocados ali mesmo: valem para todo agente que usa o global. */
function GlobalModelRow() {
  const t = useMessages().runs.models;
  const globalModel = useCoreStore((s) => s.globalModel);
  const setGlobalModel = useCoreStore((s) => s.setGlobalModel);
  const save = (models: ModelRef[]) =>
    void setGlobalModel(models[0] ?? null).catch((error: unknown) => notifyError(t.changeGlobalError, error));
  return (
    <Group gap={6} wrap="nowrap" px={4} py={6} data-testid="queue-models-global">
      <Text size="xs" c="var(--o-accent)" style={{ flexShrink: 0, width: 64 }}>
        {t.globalModel}
      </Text>
      <AgentModelSelect
        value={globalModel ? [globalModel] : []}
        onChange={save}
        ariaLabel={t.globalModel}
        size="compact"
        isClearable={false}
        withinPortal={false}
      />
    </Group>
  );
}

/** No chat de fila, cada agente usa o seu LLM e esforço: em vez do seletor, o resumo deles, trocados ali mesmo. */
export function QueueModelsSummary({ agents, providers }: QueueModelsSummaryProps) {
  const t = useMessages().runs.models;
  const [opened, setOpened] = useState(false);
  const withoutModel = agentsWithoutModel(agents);
  const label = t.agentsModels(agents.length);

  return (
    <Popover
      opened={opened}
      onChange={setOpened}
      position="top-end"
      width={460}
      shadow="lg"
      radius="md"
      withinPortal
      // Limita a altura ao espaço livre da janela; o que passar rola na lista dos agentes (o LLM global fica fixo embaixo).
      middlewares={{ size: { padding: PANEL_WINDOW_MARGIN_PX } }}
    >
      <Popover.Target>
        <ControlButton onClick={() => setOpened((o) => !o)} aria-expanded={opened} testId="queue-models-summary">
          {withoutModel.length > 0 ? <IconAlertTriangle size={15} color="var(--mantine-color-yellow-filled)" /> : <IconCpu size={15} />}
          {label}
          <IconChevronDown size={14} />
        </ControlButton>
      </Popover.Target>
      <Popover.Dropdown p={8} className={classes.dropdown} data-testid="queue-models-list">
        {/* 12px em volta, como nas laterais do painel: em cima, 8 do painel + 4; embaixo, 6 + os 6 da linha do agente. */}
        <Text size="11px" fw={600} c="dimmed" px={4} pt={4} pb={6}>
          {t.summaryTitle}
        </Text>
        <ScrollArea
          type="auto"
          scrollbarSize={6}
          classNames={{ root: classes.agentList, viewport: classes.agentListViewport }}
          data-testid="queue-models-scroll"
        >
          <Stack gap={0}>
            {agents.map((agent) => (
              <AgentModelsRow key={agent.id} agent={agent} providers={providers} />
            ))}
          </Stack>
        </ScrollArea>
        <Divider my={4} />
        <GlobalModelRow />
      </Popover.Dropdown>
    </Popover>
  );
}
