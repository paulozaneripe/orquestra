import {
  Alert,
  Badge,
  Button,
  Group,
  Modal,
  Paper,
  Select,
  SimpleGrid,
  Stack,
  Text,
  Textarea,
  TextInput,
  Tooltip,
  UnstyledButton,
} from '@mantine/core';
import { IconBrandChrome, IconInfoCircle, IconTrash } from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import { AGENT_COLORS, AGENT_GLYPHS, DEFAULT_AGENT_APPEARANCE } from '../../config/agentAppearance';
import { AGENT_PHASE_ORDER } from '../../config/queueFlow';
import type { AgentAppearance, AgentPhase, AgentProfile, ModelRef, ModelSource } from '../../core/types';
import { useSubmission } from '../../hooks/useSubmission';
import { useMessages } from '../../i18n';
import { useCoreStore } from '../../stores/useCoreStore';
import { useUiStore } from '../../stores/useUiStore';
import { AgentIcon } from '../atoms/AgentIcon';
import { countCharacters } from '../../utils/text';
import { AgentModelChoice } from '../molecules/AgentModelFields';
import { ColorSwatchPicker } from '../molecules/ColorSwatchPicker';
import { deleteButtonProps } from '../molecules/deleteButton';
import { ErrorAlert } from '../molecules/ErrorAlert';
import classes from './AgentEditorModal.module.css';

const sameModels = (a: ModelRef[], b: ModelRef[]) =>
  a.length === b.length && a.every((m, i) => m.providerId === b[i].providerId && m.model === b[i].model && m.effort === b[i].effort);

/** Escolha de LLM que o agente tem salva: o global é o padrão. */
const savedModelSource = (agent: AgentProfile | null): ModelSource => (!agent || agent.usesGlobalModel ? 'global' : 'specific');

interface AgentFormProps {
  editing: AgentProfile | null;
  onDone: () => void;
}

function AgentForm({ editing, onDone }: AgentFormProps) {
  const m = useMessages();
  const t = m.runs.agentEditor;
  const { createAgent, updateAgent, deleteAgent } = useCoreStore.getState();
  const [name, setName] = useState(editing?.name ?? '');
  const [description, setDescription] = useState(editing?.description ?? '');
  const [systemPrompt, setSystemPrompt] = useState(editing?.systemPrompt ?? '');
  const [appearance, setAppearance] = useState<AgentAppearance>(editing?.appearance ?? DEFAULT_AGENT_APPEARANCE);
  const [modelSource, setModelSource] = useState<ModelSource>(savedModelSource(editing));
  const [models, setModels] = useState<ModelRef[]>(editing?.ownModels ?? []);
  const [phase, setPhase] = useState<AgentPhase>(editing?.phase ?? 'free');
  const [isConfirmingDelete, setIsConfirmingDelete] = useState(false);
  const { isSaving, error, run } = useSubmission(onDone);

  const canSubmit = name.trim() !== '' && systemPrompt.trim() !== '';

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit) return;
    const draft = { name, description, systemPrompt, appearance, modelSource, models: modelSource === 'global' ? [] : models, phase };
    void run(() => (editing ? updateAgent(editing.id, draft) : createAgent(draft)));
  };

  return (
    <Stack component="form" gap="sm" onSubmit={submit} data-testid="agent-editor">
      {/* Aparência e nome numa linha; descrição e LLM (global ou específico) logo abaixo. */}
      <Group gap="sm" wrap="nowrap" align="flex-end">
        <Paper className={classes.preview} radius="md" withBorder>
          <AgentIcon appearance={appearance} size={36} />
        </Paper>
        <TextInput
          label={t.name}
          placeholder={t.namePlaceholder}
          value={name}
          onChange={(e) => setName(e.currentTarget.value)}
          maxLength={40}
          required
          style={{ flex: 1, minWidth: 0 }}
        />
        <Select
          label={
            <Group gap={4} wrap="nowrap" component="span">
              {t.phase}
              <Tooltip label={t.phaseDescription} multiline w={240} openDelay={200}>
                <IconInfoCircle size={14} color="var(--o-text-dimmed)" aria-label={t.phaseDescription} />
              </Tooltip>
            </Group>
          }
          data={AGENT_PHASE_ORDER.map((value) => ({ value, label: t.phases[value].label }))}
          value={phase}
          onChange={(value) => value && setPhase(value as AgentPhase)}
          allowDeselect={false}
          w={200}
          renderOption={({ option }) => (
            <div>
              <Text size="sm">{option.label}</Text>
              <Text size="xs" c="dimmed">
                {t.phases[option.value as AgentPhase].description}
              </Text>
            </div>
          )}
          comboboxProps={{ withinPortal: true, width: 300, position: 'bottom-end' }}
          data-testid="agent-phase"
        />
      </Group>
      <TextInput
        label={t.description}
        placeholder={t.descriptionPlaceholder}
        value={description}
        onChange={(e) => setDescription(e.currentTarget.value)}
      />
      <AgentModelChoice source={modelSource} onSourceChange={setModelSource} models={models} onModelsChange={setModels} maxModels={1} />

      <Textarea
        label={t.instructions}
        description={t.instructionsDescription}
        placeholder={t.instructionsPlaceholder}
        value={systemPrompt}
        onChange={(e) => setSystemPrompt(e.currentTarget.value)}
        autosize
        minRows={2}
        maxRows={6}
        required
      />

      <div>
        <Text size="sm" fw={500} mb={6}>
          {t.icon}
        </Text>
        <SimpleGrid cols={12} spacing={6} verticalSpacing={6}>
          {AGENT_GLYPHS.map(({ key, label, icon: Glyph }) => {
            const isSelected = key === appearance.glyph;
            return (
              <Tooltip key={key} label={label} openDelay={300}>
                <UnstyledButton
                  className={classes.glyph}
                  data-selected={isSelected || undefined}
                  style={isSelected ? { background: appearance.color } : undefined}
                  onClick={() => setAppearance((a) => ({ ...a, glyph: key }))}
                  aria-label={label}
                  aria-pressed={isSelected}
                >
                  <Glyph size={18} stroke={1.8} />
                </UnstyledButton>
              </Tooltip>
            );
          })}
        </SimpleGrid>
      </div>

      <div>
        <Text size="sm" fw={500} mb={6}>
          {t.color}
        </Text>
        <ColorSwatchPicker colors={AGENT_COLORS} value={appearance.color} onChange={(color) => setAppearance((a) => ({ ...a, color }))} />
      </div>

      <ErrorAlert error={error} />

      <Group justify="space-between">
        {editing ? (
          <Button
            {...deleteButtonProps(isConfirmingDelete)}
            leftSection={<IconTrash size={16} />}
            loading={isSaving && isConfirmingDelete}
            onClick={() => (isConfirmingDelete ? void run(() => deleteAgent(editing.id)) : setIsConfirmingDelete(true))}
          >
            {isConfirmingDelete ? m.runs.confirmDelete : t.deleteAgent}
          </Button>
        ) : (
          <span />
        )}
        <Group gap="xs">
          <Button variant="default" onClick={onDone} disabled={isSaving}>
            {m.common.actions.cancel}
          </Button>
          <Button type="submit" loading={isSaving && !isConfirmingDelete} disabled={!canSubmit} data-testid="agent-editor-submit">
            {editing ? m.common.actions.save : t.createAgent}
          </Button>
        </Group>
      </Group>
    </Stack>
  );
}

interface BuiltInAgentFormProps {
  agent: AgentProfile;
  onDone: () => void;
}

/**
 * Agente padrão: nome e instruções do papel são fixos. Mudam o LLM (global ou específico; o Revisor tem o painel de
 * juízes) e as instruções adicionais, somadas às do papel.
 */
function BuiltInAgentForm({ agent, onDone }: BuiltInAgentFormProps) {
  const m = useMessages();
  const t = m.runs.agentEditor;
  const { configureBuiltInAgent } = useCoreStore.getState();
  const savedSource = savedModelSource(agent);
  const savedModels = agent.ownModels ?? [];
  const savedInstructions = agent.extraInstructions ?? '';
  const [modelSource, setModelSource] = useState<ModelSource>(savedSource);
  const [models, setModels] = useState<ModelRef[]>(savedModels);
  const [extraInstructions, setExtraInstructions] = useState(savedInstructions);
  const [isShowingRoleInstructions, setIsShowingRoleInstructions] = useState(false);
  const { isSaving, error, run } = useSubmission(onDone);
  const maxModels = agent.maxModels ?? 1;
  const maxInstructions = agent.maxExtraInstructions ?? 0;
  const isJudgePanel = maxModels > 1;
  // No global, só o Revisor guarda LLMs (os juízes extras).
  const chosenModels = modelSource === 'global' && !isJudgePanel ? [] : models;
  const instructionsLength = countCharacters(extraInstructions);
  const hasChanges =
    modelSource !== savedSource || !sameModels(chosenModels, savedModels) || extraInstructions.trim() !== savedInstructions.trim();
  const judgeCount = chosenModels.length + (modelSource === 'global' ? 1 : 0);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!hasChanges) return;
    void run(() => configureBuiltInAgent(agent.id, { modelSource, models: chosenModels, extraInstructions }));
  };

  return (
    <Stack component="form" gap="md" onSubmit={submit} data-testid="agent-models-editor">
      <Group gap="md" wrap="nowrap">
        <Paper className={classes.previewSmall} radius="md" withBorder>
          <AgentIcon appearance={agent.appearance} size={36} />
        </Paper>
        <div style={{ flex: 1, minWidth: 0 }}>
          <Group gap={8}>
            <Text fw={600}>{agent.name}</Text>
            <Badge size="xs" variant="light" color="gray">
              {t.builtInBadge}
            </Badge>
          </Group>
          <Text size="sm" c="dimmed">
            {agent.description}
          </Text>
        </div>
      </Group>

      <AgentModelChoice
        source={modelSource}
        onSourceChange={setModelSource}
        models={models}
        onModelsChange={setModels}
        maxModels={maxModels}
      />

      {isJudgePanel && judgeCount === 1 && (
        <Text size="xs" c="yellow">
          {t.singleJudge} {modelSource === 'global' ? t.singleJudgeAddOne : t.singleJudgeChooseMore}
        </Text>
      )}

      {agent.role === 'tester' && (
        <Alert variant="light" color="blue" icon={<IconBrandChrome size={16} />} styles={{ wrapper: { alignItems: 'flex-start' } }}>
          <Text size="sm">
            {t.testerVisualBefore}
            <b>Claude</b>
            {t.testerVisualAfter}
          </Text>
        </Alert>
      )}

      <Stack gap={4}>
        <Textarea
          label={t.extraInstructions}
          description={t.extraInstructionsDescription}
          placeholder={t.extraInstructionsPlaceholder}
          value={extraInstructions}
          onChange={(e) => setExtraInstructions(e.currentTarget.value)}
          error={instructionsLength > maxInstructions ? t.maxCharacters(maxInstructions) : undefined}
          autosize
          minRows={3}
          maxRows={8}
          data-testid="agent-extra-instructions"
        />
        <Group justify="space-between" gap="xs">
          <Button variant="subtle" size="compact-xs" onClick={() => setIsShowingRoleInstructions((shown) => !shown)}>
            {isShowingRoleInstructions ? t.hideRoleInstructions : t.showRoleInstructions}
          </Button>
          <Text size="xs" c={instructionsLength > maxInstructions ? 'red' : 'dimmed'}>
            {instructionsLength}/{maxInstructions}
          </Text>
        </Group>
        {isShowingRoleInstructions && (
          <Paper withBorder radius="md" p="xs" className={classes.roleInstructions}>
            <Text size="xs" c="dimmed" style={{ whiteSpace: 'pre-wrap' }}>
              {agent.systemPrompt}
            </Text>
          </Paper>
        )}
      </Stack>

      <ErrorAlert error={error} />

      <Group justify="flex-end" gap="xs">
        <Button variant="default" onClick={onDone} disabled={isSaving}>
          {m.common.actions.cancel}
        </Button>
        <Button
          type="submit"
          loading={isSaving}
          disabled={!hasChanges || instructionsLength > maxInstructions}
          data-testid="agent-models-submit"
        >
          {m.common.actions.save}
        </Button>
      </Group>
    </Stack>
  );
}

/** Criação e edição de agentes personalizados; nos agentes padrão, o LLM e as instruções adicionais. */
export function AgentEditorModal() {
  const t = useMessages().runs.agentEditor;
  const target = useUiStore((s) => s.agentEditor);
  const closeAgentEditor = useUiStore((s) => s.closeAgentEditor);
  const agents = useCoreStore((s) => s.agents);
  const editing = target?.mode === 'edit' ? (agents.find((a) => a.id === target.agentId) ?? null) : null;

  // Se o agente em edição sumir (ex.: excluído), fecha o editor.
  useEffect(() => {
    if (target?.mode === 'edit' && !editing) closeAgentEditor();
  }, [target, editing, closeAgentEditor]);

  return (
    <Modal
      opened={target !== null}
      onClose={closeAgentEditor}
      title={editing ? t.editTitle(editing.name) : t.createAgent}
      size={editing?.isBuiltIn ? 560 : 720}
      radius="lg"
      centered
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
    >
      {target && editing?.isBuiltIn && <BuiltInAgentForm key={editing.id} agent={editing} onDone={closeAgentEditor} />}
      {target && !editing?.isBuiltIn && <AgentForm key={editing?.id ?? 'new'} editing={editing} onDone={closeAgentEditor} />}
    </Modal>
  );
}
