import {
  CloseButton,
  Combobox,
  Group,
  Input,
  InputBase,
  Pill,
  PillsInput,
  Popover,
  SegmentedControl,
  Select,
  Stack,
  Text,
  Tooltip,
  UnstyledButton,
  type SelectProps,
} from '@mantine/core';
import { IconCheck, IconCpu, IconLock } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';

import { effectiveEffort, effortLabel, effortTextColor } from '../../config/chatSettings';
import { usesUserAccount } from '../../config/providerAccountGuides';
import type { Effort, EffortScaleLevel, ModelRef, ModelSource, ProviderInfo } from '../../core/types';
import { useMessages } from '../../i18n';
import { findModelName, findProvider, useCoreStore } from '../../stores/useCoreStore';
import { modelsForSource, sameModelRef as sameRef } from '../../utils/agents';
import { errorMessage } from '../../utils/errors';
import { DashedAddButton } from '../atoms/DashedAddButton';
import { EffortName } from '../atoms/EffortName';
import classes from './AgentModelFields.module.css';
import { ModelCascade } from './ModelCascade';

interface ModelPickerPopoverProps {
  value: ModelRef[];
  onPick: (ref: ModelRef) => void;
  isBlocked?: (ref: ModelRef) => boolean;
  /** Fecha ao escolher (campo de um modelo só); o painel de juízes continua aberto. */
  closeOnPick: boolean;
  /** Campo que abre o menu; em modo controlado o Popover não alterna sozinho, então o campo recebe o toggle. */
  target: (toggle: () => void) => ReactNode;
  /**
   * Fora de um portal quando o campo já está num painel flutuante: um clique no menu não fecha o painel de fora. Aí o
   * menu fica fixo na janela, para não ser cortado pela rolagem do painel.
   */
  withinPortal?: boolean;
  /** Provedores e modelos do menu; sem eles, todos os das contas do usuário. */
  providers?: ProviderInfo[];
  /** Item fixo no topo do menu; recebe como fechá-lo. */
  header?: (close: () => void) => ReactNode;
}

/** Posição do menu de um campo: fixa na janela quando fora de um portal (ver `ModelPickerPopoverProps.withinPortal`). */
export const nestedFloatingStrategy = (withinPortal: boolean) => (withinPortal ? 'absolute' : 'fixed');

/** Campo que abre o menu em cascata dos modelos dos provedores reais (os não conectados ficam desabilitados). */
export function ModelPickerPopover({
  value,
  onPick,
  isBlocked,
  closeOnPick,
  target,
  withinPortal = true,
  providers: offered,
  header,
}: ModelPickerPopoverProps) {
  const [opened, setOpened] = useState(false);
  const accounts = useCoreStore((s) => s.providers).filter(usesUserAccount);
  const providers = offered ?? accounts;
  return (
    <Popover
      opened={opened}
      onChange={setOpened}
      position="bottom-start"
      shadow="lg"
      radius="md"
      withinPortal={withinPortal}
      floatingStrategy={nestedFloatingStrategy(withinPortal)}
    >
      <Popover.Target>{target(() => setOpened((o) => !o))}</Popover.Target>
      <Popover.Dropdown p={0}>
        <ModelCascade
          providers={providers}
          isSelected={(ref) => value.some((v) => sameRef(v, ref))}
          isBlocked={isBlocked}
          header={header?.(() => setOpened(false))}
          onPick={(ref) => {
            onPick(ref);
            if (closeOnPick) setOpened(false);
          }}
        />
      </Popover.Dropdown>
    </Popover>
  );
}

/** Opção fixa no topo do menu de modelos, que não é um modelo (ex.: "Global" ou "Padrão"). */
export interface PinnedModelOption {
  label: string;
  /** Texto do campo com ela escolhida; sem ele, o rótulo. */
  fieldLabel?: string;
  description: string;
  isSelected: boolean;
  onPick: () => void;
}

export function PinnedOptionButton({ option, close }: { option: PinnedModelOption; close: () => void }) {
  const pick = () => {
    option.onPick();
    close();
  };
  return (
    <UnstyledButton className={classes.pinnedOption} onClick={pick} data-testid="model-pinned-option">
      <span className={classes.pinnedText}>
        <Text size="13px" lh="20px">
          {option.label}
        </Text>
        <Text size="xs" c="dimmed">
          {option.description}
        </Text>
      </span>
      {option.isSelected && <IconCheck size={16} />}
    </UnstyledButton>
  );
}

function useModelName() {
  const providers = useCoreStore((s) => s.providers);
  return (ref: ModelRef) => findModelName(providers, ref.providerId, ref.model);
}

type EffortSelectProps = Omit<SelectProps, 'value' | 'onChange' | 'data'> & {
  /** Modelo do agente; sem ele (ou sem controle de esforço no modelo) o campo fica desabilitado. */
  model: ModelRef | undefined;
  onChange: (effort: Effort) => void;
  /** Restringe os níveis que o modelo aceita (ex.: o LLM do Orquestrador só até o médio). */
  limitLevels?: (supported: Effort[]) => Effort[];
  /** Cor do nível escolhido (bolinha e texto do campo); sem ela, a do custo na escala. A lista fica sem cor. */
  colorOf?: (effort: Effort, scale: EffortScaleLevel[]) => string | undefined;
};

/** Esforço de um LLM do agente, só com os níveis que o modelo aceita; a bolinha e o texto seguem a cor do custo do nível. */
export function EffortSelect({ model, onChange, limitLevels, colorOf, ...selectProps }: EffortSelectProps) {
  const t = useMessages().runs.models;
  const providers = useCoreStore((s) => s.providers);
  const effortScale = useCoreStore((s) => s.effortScale);
  const info = model && findProvider(providers, model.providerId)?.models.find((m) => m.id === model.model);
  const accepted = info?.effortLevels ?? [];
  const supported = limitLevels ? limitLevels(accepted) : accepted;
  const applied = model ? effectiveEffort(model.effort, supported, effortScale) : null;
  const colorFor = colorOf ?? effortTextColor;
  const dotColor = (applied && colorFor(applied, effortScale)) ?? 'var(--o-text-dimmed)';
  return (
    <Select
      data-testid="agent-model-effort"
      {...selectProps}
      allowDeselect={false}
      disabled={!applied || selectProps.disabled}
      placeholder={model ? t.noEffortAdjust : t.chooseModel}
      value={applied}
      leftSection={applied && <span style={{ width: 8, height: 8, borderRadius: '50%', background: dotColor }} />}
      styles={{ input: { color: applied ? colorFor(applied, effortScale) : undefined } }}
      onChange={(level) => level && onChange(level as Effort)}
      data={supported.map((level) => ({ value: level, label: effortLabel(level) }))}
      renderOption={({ option }) => <EffortName effort={option.value} scale={effortScale} />}
    />
  );
}

interface JudgeEffortFieldsProps {
  value: ModelRef[];
  onChange: (models: ModelRef[]) => void;
  /** O LLM global como primeiro juiz: o esforço dele aparece, mas só se troca no LLM global. */
  fixedJudge?: ModelRef | null;
}

/** Esforço de cada juiz do painel, com o nome do modelo ao lado (são vários). */
function JudgeEffortFields({ value, onChange, fixedJudge }: JudgeEffortFieldsProps) {
  const t = useMessages().runs.models;
  const modelName = useModelName();
  if (value.length === 0 && !fixedJudge) return null;
  const setEffort = (index: number, effort: Effort) => onChange(value.map((ref, i) => (i === index ? { ...ref, effort } : ref)));
  return (
    <Stack gap={6} data-testid="agent-model-efforts">
      <Text size="sm" fw={500}>
        {t.effort}
      </Text>
      {fixedJudge && (
        <Group gap="sm" wrap="nowrap">
          <Text size="sm" c="dimmed" style={{ flex: 1, minWidth: 0 }} truncate="end">
            {t.withGlobal(modelName(fixedJudge))}
          </Text>
          <EffortSelect size="xs" w={130} model={fixedJudge} onChange={() => undefined} disabled aria-label={t.globalEffortAria} />
        </Group>
      )}
      {value.map((ref, index) => (
        <Group key={`${ref.providerId}::${ref.model}`} gap="sm" wrap="nowrap">
          <Text size="sm" c="dimmed" style={{ flex: 1, minWidth: 0 }} truncate="end">
            {modelName(ref)}
          </Text>
          <EffortSelect
            size="xs"
            w={130}
            model={ref}
            onChange={(effort) => setEffort(index, effort)}
            aria-label={t.effortOf(modelName(ref))}
          />
        </Group>
      ))}
    </Stack>
  );
}

interface AgentModelSelectProps {
  value: ModelRef[];
  onChange: (models: ModelRef[]) => void;
  /** Sem rótulo (linha compacta), o campo é nomeado por `ariaLabel`. */
  label?: string;
  description?: string;
  ariaLabel?: string;
  /** `compact` na linha do resumo dos LLMs da fila: campos baixos, letra e ícones menores. */
  size?: 'compact' | 'sm';
  /** Linha compacta: sem o botão de limpar (o LLM não fica vazio por engano). */
  isClearable?: boolean;
  /** `false` dentro de um painel flutuante (ver `ModelPickerPopover`). */
  withinPortal?: boolean;
  /** Modelos que não podem ser escolhidos aqui (ex.: os outros juízes do painel). */
  blocked?: ModelRef[];
  /** Só exibe (ex.: o LLM global como primeiro juiz, trocado em outro lugar). */
  isDisabled?: boolean;
  /** Opção fixa no topo do menu; escolhida, o campo mostra o nome dela e o esforço (o de `value`) fica só para leitura. */
  pinnedOption?: PinnedModelOption;
}

/**
 * LLM único de um agente da fila e o esforço dele: dois campos lado a lado, devolvidos soltos para o formulário
 * encaixá-los na mesma linha dos outros (o pai é um Group alinhado pela base).
 */
export function AgentModelSelect({
  value,
  onChange,
  label,
  description,
  ariaLabel,
  size = 'sm',
  isClearable = true,
  withinPortal = true,
  blocked = [],
  isDisabled = false,
  pinnedOption,
}: AgentModelSelectProps) {
  const t = useMessages().runs.models;
  const modelName = useModelName();
  const current = value[0];
  const isCompact = size === 'compact';
  const inputSize = isCompact ? 'xs' : 'sm';
  const inputClassNames = isCompact ? { input: classes.compactInput } : undefined;
  return (
    <>
      <ModelPickerPopover
        value={pinnedOption?.isSelected ? [] : value}
        closeOnPick
        withinPortal={withinPortal}
        header={pinnedOption && ((close) => <PinnedOptionButton option={pinnedOption} close={close} />)}
        isBlocked={(ref) => blocked.some((b) => sameRef(b, ref))}
        // Trocar de modelo mantém o esforço escolhido (o núcleo ajusta se o novo modelo não o aceitar).
        onPick={(ref) => onChange([{ ...ref, effort: current?.effort ?? ref.effort }])}
        target={(toggle) => (
          <InputBase
            component="button"
            type="button"
            pointer
            label={label}
            description={description}
            aria-label={label ? undefined : ariaLabel}
            size={inputSize}
            classNames={inputClassNames}
            disabled={isDisabled}
            leftSection={isCompact ? undefined : <IconCpu size={16} />}
            rightSectionWidth={isCompact ? 22 : undefined}
            rightSection={
              current && isClearable ? (
                <CloseButton
                  size="sm"
                  aria-label={t.clearModel}
                  onClick={(event) => {
                    event.stopPropagation();
                    onChange([]);
                  }}
                />
              ) : (
                <Combobox.Chevron />
              )
            }
            rightSectionPointerEvents={current && isClearable ? 'all' : 'none'}
            onClick={toggle}
            style={{ flex: 1, minWidth: 0 }}
            data-testid="agent-model-select"
          >
            {pinnedOption?.isSelected ? (
              (pinnedOption.fieldLabel ?? pinnedOption.label)
            ) : current ? (
              modelName(current)
            ) : (
              <Input.Placeholder>{t.notDefinedYet}</Input.Placeholder>
            )}
          </InputBase>
        )}
      />
      <EffortSelect
        label={label && t.effort}
        aria-label={label ? undefined : t.effortOf(ariaLabel ?? t.llm)}
        size={inputSize}
        classNames={inputClassNames}
        w={isCompact ? 92 : 150}
        leftSectionWidth={isCompact ? 20 : undefined}
        rightSectionWidth={isCompact ? 20 : undefined}
        disabled={isDisabled || pinnedOption?.isSelected}
        style={{ flexShrink: 0 }}
        model={current}
        onChange={(effort) => current && onChange([{ ...current, effort }])}
        comboboxProps={{ withinPortal, floatingStrategy: nestedFloatingStrategy(withinPortal) }}
      />
    </>
  );
}

interface JudgePanelSelectProps {
  /** Os juízes próprios do agente (sem o fixo). */
  value: ModelRef[];
  onChange: (models: ModelRef[]) => void;
  /** Limite do painel, vindo do núcleo; conta o juiz fixo. */
  maxJudges: number;
  /** O LLM global como primeiro juiz: fixo e bloqueado no campo e no menu (troca no LLM global). */
  fixedJudge?: ModelRef | null;
}

/**
 * Painel de juízes do Revisor: vários LLMs, cada modelo uma vez, na ordem escolhida. Clicar num modelo marca ou desmarca.
 * Sem rótulo: quem o usa já tem o título "Juízes" ao lado do switch global/específico.
 */
export function JudgePanelSelect({ value, onChange, maxJudges, fixedJudge = null }: JudgePanelSelectProps) {
  const t = useMessages().runs.models;
  const modelName = useModelName();
  const isFull = value.length + (fixedJudge ? 1 : 0) >= maxJudges;
  const description = t.judgePanelDescription(maxJudges, fixedJudge !== null);
  const toggle = (ref: ModelRef) => onChange(value.some((v) => sameRef(v, ref)) ? value.filter((v) => !sameRef(v, ref)) : [...value, ref]);
  return (
    <Stack gap="sm">
      <ModelPickerPopover
        value={value}
        closeOnPick={false}
        onPick={toggle}
        isBlocked={(ref) => (fixedJudge !== null && sameRef(fixedJudge, ref)) || (isFull && !value.some((v) => sameRef(v, ref)))}
        target={(toggleOpen) => (
          <PillsInput
            pointer
            description={description}
            aria-label={t.judges}
            leftSection={<IconCpu size={16} />}
            rightSection={<Combobox.Chevron />}
            rightSectionPointerEvents="none"
            onClick={toggleOpen}
            data-testid="judge-panel-select"
          >
            <Pill.Group>
              {value.length === 0 && !fixedJudge && <Input.Placeholder>{t.chooseJudges}</Input.Placeholder>}
              {fixedJudge && (
                <Tooltip label={t.fixedJudgeTooltip} openDelay={300}>
                  <Pill className={classes.fixedPill} data-testid="judge-fixed-pill">
                    <IconLock size={11} className={classes.fixedPillIcon} />
                    {t.withGlobal(modelName(fixedJudge))}
                  </Pill>
                </Tooltip>
              )}
              {value.map((ref) => (
                <Pill key={`${ref.providerId}::${ref.model}`} withRemoveButton onRemove={() => toggle(ref)}>
                  {modelName(ref)}
                </Pill>
              ))}
            </Pill.Group>
          </PillsInput>
        )}
      />
      <JudgeEffortFields value={value} onChange={onChange} fixedJudge={fixedJudge} />
    </Stack>
  );
}

interface AddModelButtonProps {
  label: string;
  /** Modelos que já estão em uso: ficam bloqueados no menu. */
  blocked: ModelRef[];
  onPick: (ref: ModelRef) => void;
  /** `false` dentro de um painel flutuante (ver `ModelPickerPopover`). */
  withinPortal?: boolean;
}

/** Botão tracejado que abre o menu de modelos e soma o escolhido (ex.: mais um juiz no painel do Revisor). */
export function AddModelButton({ label, blocked, onPick, withinPortal = true }: AddModelButtonProps) {
  return (
    <ModelPickerPopover
      value={[]}
      closeOnPick
      withinPortal={withinPortal}
      isBlocked={(ref) => blocked.some((b) => sameRef(b, ref))}
      onPick={onPick}
      target={(toggle) => <DashedAddButton label={label} onClick={toggle} data-testid="add-model-button" />}
    />
  );
}

/** Nome e esforço do LLM global numa linha, ex.: "Claude Opus 5.5 · Médio". */
export function useGlobalModelLabel(): string | null {
  const modelName = useModelName();
  const globalModel = useCoreStore((s) => s.globalModel);
  const providers = useCoreStore((s) => s.providers);
  const effortScale = useCoreStore((s) => s.effortScale);
  if (!globalModel) return null;
  const info = findProvider(providers, globalModel.providerId)?.models.find((m) => m.id === globalModel.model);
  const applied = effectiveEffort(globalModel.effort, info?.effortLevels ?? [], effortScale);
  return applied ? `${modelName(globalModel)} · ${effortLabel(applied)}` : modelName(globalModel);
}

interface AgentModelChoiceProps {
  source: ModelSource;
  onSourceChange: (source: ModelSource) => void;
  /** Os LLMs do próprio agente: o específico, ou os juízes extras do Revisor no global. */
  models: ModelRef[];
  onModelsChange: (models: ModelRef[]) => void;
  /** Limite de LLMs do papel (o painel do Revisor aceita vários). */
  maxModels: number;
}

/**
 * De onde vem o LLM do agente: o global (o padrão, para quem não quer escolher agente por agente) ou um específico. No
 * Revisor, o global é o primeiro juiz e dá para somar juízes extras.
 */
export function AgentModelChoice({ source, onSourceChange, models, onModelsChange, maxModels }: AgentModelChoiceProps) {
  const t = useMessages().runs.models;
  const globalModel = useCoreStore((s) => s.globalModel);
  const globalLabel = useGlobalModelLabel();
  const isJudgePanel = maxModels > 1;
  const changeSource = (next: ModelSource) => {
    onSourceChange(next);
    onModelsChange(modelsForSource(next, models, globalModel, maxModels));
  };
  return (
    <Stack gap="xs" data-testid="agent-model-choice">
      <Group justify="space-between" wrap="nowrap">
        <Text size="sm" fw={500}>
          {isJudgePanel ? t.judges : t.llm}
        </Text>
        <SegmentedControl
          size="xs"
          value={source}
          onChange={(value) => changeSource(value as ModelSource)}
          data={[
            { value: 'global', label: t.sourceUseGlobal },
            { value: 'specific', label: t.sourceSpecific },
          ]}
          data-testid="agent-model-source"
        />
      </Group>
      {/* No painel de juízes, o global aparece dentro do campo, como o primeiro juiz; aqui só o aviso de que falta. */}
      {source === 'global' && (!isJudgePanel || !globalLabel) && (
        <Text size="xs" c={globalLabel ? 'dimmed' : 'yellow'} data-testid="agent-global-model">
          {globalLabel ? t.globalSummary(globalLabel) : t.globalNotDefined}
        </Text>
      )}
      {source === 'global' && isJudgePanel && (
        <JudgePanelSelect value={models} onChange={onModelsChange} maxJudges={maxModels} fixedJudge={globalModel} />
      )}
      {source === 'specific' && isJudgePanel && <JudgePanelSelect value={models} onChange={onModelsChange} maxJudges={maxModels} />}
      {source === 'specific' && !isJudgePanel && (
        <Group gap="sm" wrap="nowrap" align="flex-end">
          <AgentModelSelect value={models} onChange={onModelsChange} label={t.model} />
        </Group>
      )}
    </Stack>
  );
}

/** LLM e esforço globais dos agentes (sem rótulo: a linha da tabela já os nomeia): gravados na hora, valem para quem usa o global. */
export function GlobalModelField({ isClearable = true, withinPortal = true }: Pick<AgentModelSelectProps, 'isClearable' | 'withinPortal'>) {
  const t = useMessages().runs.models;
  const globalModel = useCoreStore((s) => s.globalModel);
  const setGlobalModel = useCoreStore((s) => s.setGlobalModel);
  const [error, setError] = useState<string | null>(null);
  const save = (models: ModelRef[]) => {
    setError(null);
    setGlobalModel(models[0] ?? null).catch((cause: unknown) => setError(errorMessage(cause)));
  };
  return (
    <Stack gap={4} style={{ flex: 1, minWidth: 0 }} data-testid="global-model-field">
      <Group gap={8} wrap="nowrap">
        <AgentModelSelect
          value={globalModel ? [globalModel] : []}
          onChange={save}
          ariaLabel={t.globalModel}
          size="compact"
          isClearable={isClearable}
          withinPortal={withinPortal}
        />
      </Group>
      {error && (
        <Text size="xs" c="red">
          {error}
        </Text>
      )}
    </Stack>
  );
}
