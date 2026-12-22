import { Alert, Button, Group, Modal, Radio, Select, Stack, Tabs, Text } from '@mantine/core';
import {
  IconAlertCircle,
  IconAlertTriangle,
  IconBolt,
  IconClick,
  IconCopy,
  IconHandStop,
  IconHelp,
  IconListCheck,
  IconPlayerPlay,
  IconPlus,
  IconSparkles,
  IconTrash,
  type Icon,
} from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import {
  DEFAULT_QUEUE_FLOW,
  hasResultApproval,
  PLAN_APPROVAL_ORDER,
  PUBLICATION_ORDER,
  RECOVERY_ORDER,
  recoveryOf,
  RESULT_APPROVAL_ORDER,
  resultApprovalOf,
  stepPoliciesFor,
  unattendedReturnsOf,
} from '../../config/queueFlow';
import type {
  AgentProfile,
  OrchestrationQueue,
  OrderProblem,
  PublicationMode,
  QueueDraft,
  QueueFlow,
  RecoveryMode,
  ResultApproval,
} from '../../core/types';
import { useSubmission } from '../../hooks/useSubmission';
import { useMessages, type Messages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { selectIsYoutrackConnected, useSetupStore } from '../../stores/useSetupStore';
import { useToolStore } from '../../stores/useToolStore';
import { selectIsStackedEditorOpen, useUiStore } from '../../stores/useUiStore';
import { AgentIcon } from '../atoms/AgentIcon';
import { ErrorAlert } from '../molecules/ErrorAlert';
import { PILL_TAB_COUNT_CLASS, PILL_TABS_PROPS } from '../molecules/pillTabs';
import { QueueFlowStop } from '../molecules/QueueFlowStop';
import { deleteButtonProps } from '../molecules/deleteButton';
import { QueueNameHeader } from '../molecules/QueueNameHeader';
import { SortableAgentList } from '../molecules/SortableAgentList';
import { UnattendedReturnsSetting } from '../molecules/UnattendedReturnsSetting';
import classes from './QueueEditorModal.module.css';

/** Posição sugerida ao adicionar: obrigatórios entram antes do primeiro agente de etapa posterior; personalizados no fim. */
function suggestedIndex(queue: AgentProfile[], agent: AgentProfile) {
  if (agent.stage === undefined) return queue.length;
  const index = queue.findIndex((a) => a.stage !== undefined && a.stage > agent.stage!);
  return index === -1 ? queue.length : index;
}

const sameIds = (a: string[], b: string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

const flowOf = (flow: QueueFlow): QueueFlow => ({
  planApproval: flow.planApproval,
  publication: flow.publication,
  stepPolicies: { ...flow.stepPolicies },
  recovery: recoveryOf(flow),
  maxUnattendedReturns: unattendedReturnsOf(flow),
});

/** Mesmo fluxo, comparando só as regras de resultado que valem para os agentes da fila (sem as `never`). */
const sameFlow = (a: QueueFlow, b: QueueFlow, agents: AgentProfile[]) =>
  a.planApproval === b.planApproval &&
  a.publication === b.publication &&
  recoveryOf(a) === recoveryOf(b) &&
  unattendedReturnsOf(a) === unattendedReturnsOf(b) &&
  JSON.stringify(stepPoliciesFor(a.stepPolicies, agents)) === JSON.stringify(stepPoliciesFor(b.stepPolicies, agents));

type EditorTab = 'team' | 'stops' | 'recovery';

interface TeamTabProps {
  queueAgents: AgentProfile[];
  agentIds: string[];
  onChange: (agentIds: string[]) => void;
  orderProblem: OrderProblem | null;
  isLocked: boolean;
}

/** Equipe: quem atua e em que ordem (arrastar, tirar, adicionar ou criar). Na fila padrão, travada. */
function TeamTab({ queueAgents, agentIds, onChange, orderProblem, isLocked }: TeamTabProps) {
  const t = useMessages().runs.queueEditor;
  const agents = useCoreStore((s) => s.agents);
  const openAgentEditor = useUiStore((s) => s.openAgentEditor);
  const available = agents.filter((a) => a.isOrchestrated && !agentIds.includes(a.id));

  const addAgent = (agentId: string | null) => {
    const agent = agents.find((a) => a.id === agentId);
    if (!agent) return;
    const next = [...agentIds];
    next.splice(suggestedIndex(queueAgents, agent), 0, agent.id);
    onChange(next);
  };

  return (
    <Stack gap="xs">
      {!isLocked && (
        <Text size="xs" c="dimmed">
          {t.hint}
        </Text>
      )}
      <SortableAgentList
        agents={queueAgents}
        onReorder={onChange}
        onRemove={(id) => onChange(agentIds.filter((a) => a !== id))}
        onEdit={(agentId) => openAgentEditor({ mode: 'edit', agentId })}
        isLocked={isLocked}
        problem={orderProblem?.agentId ? { agentId: orderProblem.agentId, message: orderProblem.message } : null}
      />
      {orderProblem && !orderProblem.agentId && (
        <Group gap={6} wrap="nowrap" c="yellow" data-testid="queue-order-problem">
          <IconAlertTriangle size={14} style={{ flexShrink: 0 }} />
          <Text size="xs">{orderProblem.message}</Text>
        </Group>
      )}
      {!isLocked && (
        <Group gap="xs" align="flex-end" wrap="nowrap" mt={4}>
          <Select
            aria-label={t.addAgent}
            placeholder={available.length ? t.addAgent : t.allAgentsInQueue}
            data={available.map((a) => ({ value: a.id, label: a.name }))}
            value={null}
            onChange={addAgent}
            disabled={available.length === 0}
            renderOption={({ option }) => {
              const agent = agents.find((a) => a.id === option.value);
              return (
                <Group gap={8} wrap="nowrap">
                  {agent && <AgentIcon appearance={agent.appearance} size={20} />}
                  <Text size="sm">{option.label}</Text>
                </Group>
              );
            }}
            comboboxProps={{ withinPortal: true }}
            style={{ flex: 1 }}
            data-testid="queue-add-agent"
          />
          <Button variant="default" leftSection={<IconPlus size={16} />} onClick={() => openAgentEditor({ mode: 'create' })}>
            {t.createAgent}
          </Button>
        </Group>
      )}
    </Stack>
  );
}

interface FlowTabProps {
  queueAgents: AgentProfile[];
  flow: QueueFlow;
  onChange: (flow: QueueFlow) => void;
}

/** Quem atua depois do agente na posição `index`: nulo quando a execução termina nele (o Publicador só atua ao publicar). */
function nextAgentName(queueAgents: AgentProfile[], index: number): string | null {
  const next = queueAgents[index + 1];
  return next && next.role !== 'publisher' ? next.name : null;
}

/** Ícones das opções de aprovação (do plano e do resultado): segue sozinho, para se houver dúvidas, sempre para. */
const APPROVAL_ICONS: Record<ResultApproval, Icon> = { never: IconPlayerPlay, whenInDoubt: IconHelp, always: IconHandStop };

/** Ícones das opções de publicação. */
const PUBLICATION_ICONS: Record<PublicationMode, Icon> = { automatic: IconBolt, onClick: IconClick, approveEachStep: IconListCheck };

/**
 * Paradas: quando a fila espera o usuário, na ordem dos agentes. A aprovação do plano no Planejador, a do resultado em
 * quem aceita essa parada e a publicação no lugar do Publicador (quem vem depois dele atua depois da publicação).
 */
function StopsTab({ queueAgents, flow, onChange }: FlowTabProps) {
  const m = useMessages();
  const t = m.runs.queueFlow;
  // O Publicador só comenta na tarefa com o YouTrack conectado: sem ele, as frases não falam do comentário.
  const commentsOnTask = useSetupStore(selectIsYoutrackConnected);
  const stops = queueAgents.flatMap((agent, index) => {
    const icon = <AgentIcon appearance={agent.appearance} size={20} />;
    const next = nextAgentName(queueAgents, index);
    if (agent.role === 'publisher')
      return [
        <QueueFlowStop
          key={agent.id}
          icon={icon}
          label={agent.name}
          info={t.publicationNote(commentsOnTask)}
          order={PUBLICATION_ORDER}
          choices={t.publication}
          icons={PUBLICATION_ICONS}
          describe={(option) => t.publication[option].description(commentsOnTask)}
          value={flow.publication}
          onChange={(publication) => onChange({ ...flow, publication })}
          testId="queue-publication"
        />,
      ];
    if (agent.role === 'planner')
      return [
        <QueueFlowStop
          key={agent.id}
          icon={icon}
          label={`${agent.name} · ${t.planApprovalLabel}`}
          order={PLAN_APPROVAL_ORDER}
          choices={t.planApproval}
          icons={APPROVAL_ICONS}
          describe={(option) => t.planApproval[option].description(next ?? m.runs.someAgent)}
          value={flow.planApproval}
          onChange={(planApproval) => onChange({ ...flow, planApproval })}
          testId="queue-plan-approval"
        />,
      ];
    if (!hasResultApproval(agent.role)) return [];
    return [
      <QueueFlowStop
        key={agent.id}
        icon={icon}
        label={agent.name}
        info={t.resultApprovalNote}
        order={RESULT_APPROVAL_ORDER}
        choices={t.resultApproval}
        icons={APPROVAL_ICONS}
        describe={(option) => t.resultApproval[option].description(next)}
        value={resultApprovalOf(flow, agent.id)}
        onChange={(value) => onChange({ ...flow, stepPolicies: { ...flow.stepPolicies, [agent.id]: value } })}
        testId={`queue-result-approval-${agent.id}`}
      />,
    ];
  });

  return (
    <Stack gap="xs">
      <Text size="xs" c="dimmed">
        {stops.length ? m.runs.queueEditor.stopsHint : m.runs.queueEditor.noStops}
      </Text>
      {stops.length > 0 && <div className={classes.stops}>{stops}</div>}
    </Stack>
  );
}

/** Quando der errado: o que a fila faz quando um agente reprova ou bloqueia e quantas voltas seguidas dá sem o usuário. */
function RecoveryTab({ flow, onChange }: Omit<FlowTabProps, 'queueAgents'>) {
  const t = useMessages().runs.queueFlow;
  const recovery = recoveryOf(flow);
  return (
    <Stack gap="xs" data-testid="queue-recovery" data-value={recovery}>
      <Text size="xs" c="dimmed">
        {t.recoveryNote}
      </Text>
      <Radio.Group value={recovery} onChange={(value) => onChange({ ...flow, recovery: value as RecoveryMode })}>
        <Stack gap={8}>
          {RECOVERY_ORDER.map((mode) => (
            <div key={mode} className={classes.option} data-checked={mode === recovery || undefined}>
              <Radio.Card value={mode} className={classes.optionChoice} data-testid={`queue-recovery-${mode}`}>
                <Group wrap="nowrap" align="flex-start" gap="sm">
                  <Radio.Indicator mt={2} />
                  <div>
                    <Text size="sm" fw={500}>
                      {t.recovery[mode].label}
                    </Text>
                    <Text size="xs" c="dimmed" mt={2}>
                      {t.recovery[mode].description}
                    </Text>
                  </div>
                </Group>
              </Radio.Card>
              {mode === 'orchestrator' && mode === recovery && (
                <UnattendedReturnsSetting
                  value={unattendedReturnsOf(flow)}
                  onChange={(maxUnattendedReturns) => onChange({ ...flow, maxUnattendedReturns })}
                />
              )}
            </div>
          ))}
        </Stack>
      </Radio.Group>
    </Stack>
  );
}

interface QueueFormProps {
  editing: OrchestrationQueue | null;
  /** A fila que o chat livre quer criar: o editor mostra a prévia e aprovar cria a fila como ficou. */
  preview?: { callId: string; draft: QueueDraft };
  /** Fila nova já preenchida (a cópia da fila padrão). */
  startingDraft?: QueueDraft;
  onDone: () => void;
}

function QueueForm({ editing, preview, startingDraft, onDone }: QueueFormProps) {
  const m = useMessages();
  const t = m.runs.queueEditor;
  const agents = useCoreStore((s) => s.agents);
  const queues = useCoreStore((s) => s.queues);
  const { createQueue, updateQueue, setQueueFlow, deleteQueue, validateQueueOrder } = useCoreStore.getState();
  const defaultQueue = queues.find((q) => q.isBuiltIn);
  // Na fila padrão a equipe e a ordem são travadas: mudam as paradas e "Quando der errado".
  const isLocked = editing?.isBuiltIn ?? false;

  // Uma fila nova parte da fila padrão; a prévia, do que o Assistente propôs.
  const initial = editing ?? preview?.draft ?? startingDraft;
  const [name, setName] = useState(initial?.name ?? '');
  const [agentIds, setAgentIds] = useState<string[]>(initial?.agentIds ?? defaultQueue?.agentIds ?? []);
  const [flow, setFlow] = useState<QueueFlow>(initial ? flowOf(initial) : DEFAULT_QUEUE_FLOW);
  const [tab, setTab] = useState<EditorTab>('team');
  const resolveApproval = useToolStore((s) => s.resolveApproval);
  const openQueueEditor = useUiStore((s) => s.openQueueEditor);
  // A cópia leva a equipe e as paradas como estão agora no editor (mesmo o que ainda não foi salvo).
  const duplicate = () =>
    openQueueEditor({ mode: 'create', draft: { name: t.copyName(name.trim() || (editing?.name ?? '')), agentIds, ...flow } });
  // A prévia vale enquanto o Assistente espera a aprovação (ela some se a resposta terminar ou alguém negar no cartão).
  const isPreviewPending = useToolStore((s) =>
    preview
      ? Object.values(s.callsByMessage).some((calls) => calls.some((c) => c.callId === preview.callId && c.status === 'awaitingApproval'))
      : false,
  );
  const [orderProblem, setOrderProblem] = useState<OrderProblem | null>(null);
  const [isConfirmingDelete, setIsConfirmingDelete] = useState(false);
  const { isSaving, error, run } = useSubmission(onDone);

  // A regra de ordem mora no núcleo: ele é consultado a cada mudança, e o aviso aparece enquanto você arrasta.
  useEffect(() => {
    let isCurrent = true;
    void validateQueueOrder(agentIds).then((problem) => isCurrent && setOrderProblem(problem));
    return () => {
      isCurrent = false;
    };
  }, [agentIds, validateQueueOrder]);

  const queueAgents = agentIds.map((id) => agents.find((a) => a.id === id)).filter((a): a is AgentProfile => Boolean(a));
  const hasChanges =
    !editing || name.trim() !== editing.name || !sameIds(agentIds, editing.agentIds) || !sameFlow(flow, editing, queueAgents);
  const canSubmit = name.trim() !== '' && agentIds.length > 0 && !orderProblem && hasChanges && (!preview || isPreviewPending);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!canSubmit) return;
    // Só as regras dos agentes que ficaram na fila: a de quem saiu seria recusada pelo núcleo.
    const savedFlow = { ...flow, stepPolicies: stepPoliciesFor(flow.stepPolicies, queueAgents) };
    if (editing && isLocked) return void run(() => setQueueFlow(editing.id, savedFlow));
    const draft: QueueDraft = { name, agentIds, ...savedFlow };
    if (preview) return void run(() => resolveApproval(preview.callId, true, draft));
    void run(() => (editing ? updateQueue(editing.id, draft) : createQueue(draft)));
  };

  return (
    <Stack component="form" gap="md" onSubmit={submit} data-testid="queue-editor">
      <QueueNameHeader name={name} onChange={setName} savedName={editing?.name} isLocked={isLocked} onClose={onDone} />

      {preview && <PreviewNotice isPending={isPreviewPending} />}

      {!editing && !preview && !startingDraft && <DescribeQueueBanner onOpen={onDone} />}

      <Tabs value={tab} onChange={(next) => next && setTab(next as EditorTab)} {...PILL_TABS_PROPS}>
        <Tabs.List>
          <Tabs.Tab
            value="team"
            // O problema de ordem impede salvar: a aba avisa mesmo quando outra está aberta.
            leftSection={orderProblem ? <IconAlertTriangle size={14} color="var(--mantine-color-yellow-5)" /> : undefined}
            rightSection={<span className={PILL_TAB_COUNT_CLASS}>{queueAgents.length}</span>}
            data-testid="queue-tab-team"
          >
            {t.tabs.team}
          </Tabs.Tab>
          <Tabs.Tab value="stops" data-testid="queue-tab-stops">
            {t.tabs.stops}
          </Tabs.Tab>
          <Tabs.Tab value="recovery" data-testid="queue-tab-recovery">
            {t.tabs.recovery}
          </Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="team" className={classes.panel} data-locked={isLocked || undefined}>
          <TeamTab queueAgents={queueAgents} agentIds={agentIds} onChange={setAgentIds} orderProblem={orderProblem} isLocked={isLocked} />
        </Tabs.Panel>
        <Tabs.Panel value="stops" className={classes.panel}>
          <StopsTab queueAgents={queueAgents} flow={flow} onChange={setFlow} />
        </Tabs.Panel>
        <Tabs.Panel value="recovery" className={classes.panel}>
          <RecoveryTab flow={flow} onChange={setFlow} />
        </Tabs.Panel>
      </Tabs>

      <ErrorAlert error={error} />

      <Group justify="space-between">
        {editing && !isLocked ? (
          <Button
            {...deleteButtonProps(isConfirmingDelete)}
            leftSection={<IconTrash size={16} />}
            loading={isSaving && isConfirmingDelete}
            onClick={() => (isConfirmingDelete ? void run(() => deleteQueue(editing.id)) : setIsConfirmingDelete(true))}
          >
            {isConfirmingDelete ? m.runs.confirmDelete : t.deleteQueue}
          </Button>
        ) : isLocked ? (
          <Button
            variant="subtle"
            leftSection={<IconCopy size={16} />}
            onClick={duplicate}
            disabled={isSaving}
            data-testid="queue-duplicate"
          >
            {t.duplicate}
          </Button>
        ) : (
          <span />
        )}
        <Group gap="xs">
          <Button variant="default" onClick={onDone} disabled={isSaving}>
            {m.common.actions.cancel}
          </Button>
          <Button type="submit" loading={isSaving && !isConfirmingDelete} disabled={!canSubmit} data-testid="queue-editor-submit">
            {submitLabel(editing, preview, m)}
          </Button>
        </Group>
      </Group>
    </Stack>
  );
}

const submitLabel = (editing: OrchestrationQueue | null, preview: QueueFormProps['preview'], m: Messages) => {
  if (preview) return m.runs.queueEditor.approveCreation;
  return editing ? m.common.actions.save : m.runs.queueEditor.createQueue;
};

/** Prévia do Assistente (roxo, como os avisos da IA) ou, se ele não espera mais a aprovação, o alerta de que nada foi criado. */
function PreviewNotice({ isPending }: { isPending: boolean }) {
  const t = useMessages().runs.queueEditor;
  if (!isPending)
    return (
      <Alert
        variant="light"
        color="orange"
        icon={<IconAlertCircle size={16} />}
        p="xs"
        data-testid="queue-editor-preview"
        data-pending="false"
      >
        <Text size="xs">{t.previewGone}</Text>
      </Alert>
    );
  return (
    <Alert variant="light" color="grape" icon={<IconSparkles size={16} />} p="xs" data-testid="queue-editor-preview" data-pending="true">
      <Text size="xs">{t.previewBanner}</Text>
    </Alert>
  );
}

/** Na criação: a outra forma de criar, descrevendo a fila no chat livre (o modal fecha e o pedido já vem começado). */
function DescribeQueueBanner({ onOpen }: { onOpen: () => void }) {
  const t = useMessages().runs.queueEditor;
  const describeQueueInFreeChat = useChatStore((s) => s.describeQueueInFreeChat);
  return (
    <Alert variant="light" color="grape" icon={<IconSparkles size={16} />} p="xs" data-testid="queue-editor-describe">
      <Group justify="space-between" wrap="nowrap" gap="sm">
        <Text size="xs">{t.describeBanner}</Text>
        <Button
          size="compact-xs"
          variant="light"
          color="grape"
          style={{ flexShrink: 0 }}
          onClick={() => {
            onOpen();
            describeQueueInFreeChat();
          }}
          data-testid="queue-editor-describe-open"
        >
          {t.describeOpen}
        </Button>
      </Group>
    </Alert>
  );
}

function editorAria(editing: OrchestrationQueue | null, preview: QueueFormProps['preview'], t: Messages['runs']['queueEditor']) {
  if (preview) return t.previewAria(preview.draft.name);
  return editing ? t.editAria(editing.name) : t.createAria;
}

/** Criação e edição de filas. Na padrão, a composição é travada e só muda como a fila anda. */
export function QueueEditorModal() {
  const t = useMessages().runs.queueEditor;
  const target = useUiStore((s) => s.queueEditor);
  const closeQueueEditor = useUiStore((s) => s.closeQueueEditor);
  const queues = useCoreStore((s) => s.queues);
  const isStackedEditorOpen = useUiStore(selectIsStackedEditorOpen);
  const editing = target?.mode === 'edit' ? (queues.find((q) => q.id === target.queueId) ?? null) : null;
  const preview = target?.mode === 'preview' ? { callId: target.callId, draft: target.draft } : undefined;
  const startingDraft = target?.mode === 'create' ? target.draft : undefined;

  // Se a fila em edição sumir (ex.: excluída), fecha o editor.
  useEffect(() => {
    if (target?.mode === 'edit' && !editing) closeQueueEditor();
  }, [target, editing, closeQueueEditor]);

  return (
    <Modal
      opened={target !== null}
      onClose={closeQueueEditor}
      closeOnEscape={!isStackedEditorOpen}
      withCloseButton={false}
      aria-label={editorAria(editing, preview, t)}
      size={620}
      radius="lg"
      centered
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
    >
      {target && (
        <QueueForm
          key={editing?.id ?? preview?.callId ?? (startingDraft ? `copy-${startingDraft.name}` : 'new')}
          editing={editing}
          preview={preview}
          startingDraft={startingDraft}
          onDone={closeQueueEditor}
        />
      )}
    </Modal>
  );
}
