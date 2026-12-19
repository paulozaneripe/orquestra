import { Alert, Button, Group, Modal, Select, Stack, Text, UnstyledButton } from '@mantine/core';
import {
  IconAlertCircle,
  IconAlertTriangle,
  IconChevronDown,
  IconGitPullRequest,
  IconHandStop,
  IconLock,
  IconPlus,
  IconSparkles,
  IconTrash,
} from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import {
  DEFAULT_QUEUE_FLOW,
  hasResultApproval,
  PLAN_APPROVAL_ORDER,
  PUBLICATION_ORDER,
  RESULT_APPROVAL_ORDER,
  resultApprovalOf,
  stepPoliciesFor,
} from '../../config/queueFlow';
import type { AgentProfile, OrchestrationQueue, QueueDraft, QueueFlow } from '../../core/types';
import { useSubmission } from '../../hooks/useSubmission';
import { useMessages, type Messages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
import { useToolStore } from '../../stores/useToolStore';
import { selectIsStackedEditorOpen, useUiStore } from '../../stores/useUiStore';
import { blockerResolver } from '../../utils/agents';
import { AgentIcon } from '../atoms/AgentIcon';
import { ErrorAlert } from '../molecules/ErrorAlert';
import { QUEUE_FLOW_STOP_HEIGHT, QueueFlowStop } from '../molecules/QueueFlowStop';
import { deleteButtonProps } from '../molecules/deleteButton';
import { QueueNameHeader } from '../molecules/QueueNameHeader';
import { SortableAgentList, type ListStop } from '../molecules/SortableAgentList';

/** Posição sugerida ao adicionar: obrigatórios entram antes do primeiro agente de etapa posterior; personalizados no fim. */
function suggestedIndex(queue: AgentProfile[], agent: AgentProfile) {
  if (agent.stage === undefined) return queue.length;
  const index = queue.findIndex((a) => a.stage !== undefined && a.stage > agent.stage!);
  return index === -1 ? queue.length : index;
}

const sameIds = (a: string[], b: string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

const flowOf = ({ planApproval, publication, stepPolicies }: QueueFlow): QueueFlow => ({
  planApproval,
  publication,
  stepPolicies: { ...stepPolicies },
});

/** Mesmas paradas, comparando só as regras de resultado que valem para os agentes da fila (sem as `never`). */
const sameFlow = (a: QueueFlow, b: QueueFlow, agents: AgentProfile[]) =>
  a.planApproval === b.planApproval &&
  a.publication === b.publication &&
  JSON.stringify(stepPoliciesFor(a.stepPolicies, agents)) === JSON.stringify(stepPoliciesFor(b.stepPolicies, agents));

/**
 * Paradas da fila na linha do tempo do editor, sobre a ordem atual: a aprovação do plano logo depois do Planejador (sem
 * ele, não há plano), a aprovação do resultado logo depois do agente aberto (`expandedAgentId`) e a publicação logo antes
 * do Publicador (sem ele, a fila não publica).
 */
function queueFlowStops(
  queueAgents: AgentProfile[],
  flow: QueueFlow,
  onChange: (flow: QueueFlow) => void,
  expandedAgentId: string | null,
  m: Messages,
): ListStop[] {
  const t = m.runs.queueFlow;
  const stops: ListStop[] = [];
  const expandedIndex = queueAgents.findIndex((a) => a.id === expandedAgentId && hasResultApproval(a.role));
  if (expandedIndex !== -1) {
    const agent = queueAgents[expandedIndex];
    stops.push({
      key: `result-approval-${agent.id}`,
      afterIndex: expandedIndex,
      height: QUEUE_FLOW_STOP_HEIGHT,
      node: (
        <QueueFlowStop
          icon={<IconHandStop size={14} />}
          label={`${t.resultApprovalLabel} · ${agent.name}`}
          info={t.resultApprovalNote}
          order={RESULT_APPROVAL_ORDER}
          choices={t.resultApproval}
          value={resultApprovalOf(flow, agent.id)}
          onChange={(approval) => onChange({ ...flow, stepPolicies: { ...flow.stepPolicies, [agent.id]: approval } })}
          testId="queue-result-approval"
        />
      ),
    });
  }
  const plannerIndex = queueAgents.findIndex((a) => a.role === 'planner');
  const publisherIndex = queueAgents.findIndex((a) => a.role === 'publisher');
  if (plannerIndex !== -1)
    stops.push({
      key: 'plan-approval',
      afterIndex: plannerIndex,
      height: QUEUE_FLOW_STOP_HEIGHT,
      node: (
        <QueueFlowStop
          icon={<IconHandStop size={14} />}
          label={t.planApprovalLabel}
          order={PLAN_APPROVAL_ORDER}
          choices={t.planApproval}
          value={flow.planApproval}
          onChange={(planApproval) => onChange({ ...flow, planApproval })}
          testId="queue-plan-approval"
        />
      ),
    });
  if (publisherIndex > 0)
    stops.push({
      key: 'publication',
      afterIndex: publisherIndex - 1,
      height: QUEUE_FLOW_STOP_HEIGHT,
      node: (
        <QueueFlowStop
          icon={<IconGitPullRequest size={14} />}
          label={t.publicationLabel}
          info={t.publicationNote}
          order={PUBLICATION_ORDER}
          choices={t.publication}
          value={flow.publication}
          onChange={(publication) => onChange({ ...flow, publication })}
          testId="queue-publication"
        />
      ),
    });
  return stops;
}

/** Na linha do agente que aceita a parada: a regra dele, curta; clicar abre (ou fecha) a parada logo abaixo. */
function ResultApprovalToggle({
  agent,
  flow,
  isOpen,
  onToggle,
}: {
  agent: AgentProfile;
  flow: QueueFlow;
  isOpen: boolean;
  onToggle: () => void;
}) {
  const t = useMessages().runs.queueFlow;
  const approval = resultApprovalOf(flow, agent.id);
  return (
    <UnstyledButton
      onClick={onToggle}
      aria-expanded={isOpen}
      aria-label={`${t.resultApprovalToggle(agent.name)}: ${t.resultApproval[approval].label}`}
      data-testid={`queue-result-toggle-${agent.id}`}
      data-value={approval}
      style={{ display: 'flex', alignItems: 'center', gap: 2, flexShrink: 0, borderRadius: 6, padding: '0 4px' }}
    >
      <Text size="xs" c={approval === 'never' ? 'dimmed' : 'yellow'}>
        {t.resultApprovalShort[approval]}
      </Text>
      <IconChevronDown size={12} style={{ transform: isOpen ? 'rotate(180deg)' : undefined, color: 'var(--o-text-dimmed)' }} />
    </UnstyledButton>
  );
}

interface QueueFormProps {
  editing: OrchestrationQueue | null;
  /** A fila que o chat livre quer criar: o editor mostra a prévia e aprovar cria a fila como ficou. */
  preview?: { callId: string; draft: QueueDraft };
  onDone: () => void;
}

function QueueForm({ editing, preview, onDone }: QueueFormProps) {
  const m = useMessages();
  const t = m.runs.queueEditor;
  const agents = useCoreStore((s) => s.agents);
  const queues = useCoreStore((s) => s.queues);
  const { createQueue, updateQueue, setQueueFlow, deleteQueue, validateQueueOrder } = useCoreStore.getState();
  const openAgentEditor = useUiStore((s) => s.openAgentEditor);
  const defaultQueue = queues.find((q) => q.isBuiltIn);
  // Na fila padrão só muda onde ela para e espera o usuário: a composição é travada.
  const isLocked = editing?.isBuiltIn ?? false;

  // Uma fila nova parte da fila padrão; a prévia, do que o Assistente propôs.
  const initial = editing ?? preview?.draft;
  const [name, setName] = useState(initial?.name ?? '');
  const [agentIds, setAgentIds] = useState<string[]>(initial?.agentIds ?? defaultQueue?.agentIds ?? []);
  const [flow, setFlow] = useState<QueueFlow>(initial ? flowOf(initial) : DEFAULT_QUEUE_FLOW);
  const [expandedAgentId, setExpandedAgentId] = useState<string | null>(null);
  const resolveApproval = useToolStore((s) => s.resolveApproval);
  // A prévia vale enquanto o Assistente espera a aprovação (ela some se a resposta terminar ou alguém negar no cartão).
  const isPreviewPending = useToolStore((s) =>
    preview
      ? Object.values(s.callsByMessage).some((calls) => calls.some((c) => c.callId === preview.callId && c.status === 'awaitingApproval'))
      : false,
  );
  const [orderProblem, setOrderProblem] = useState<string | null>(null);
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
  const available = agents.filter((a) => a.isOrchestrated && !agentIds.includes(a.id));
  const resolver = blockerResolver(queueAgents);
  const developer = queueAgents.find((a) => a.role === 'developer');
  const flowStops = queueFlowStops(queueAgents, flow, setFlow, expandedAgentId, m);
  const hasChanges =
    !editing || name.trim() !== editing.name || !sameIds(agentIds, editing.agentIds) || !sameFlow(flow, editing, queueAgents);
  const canSubmit = name.trim() !== '' && agentIds.length > 0 && !orderProblem && hasChanges && (!preview || isPreviewPending);

  const addAgent = (agentId: string | null) => {
    const agent = agents.find((a) => a.id === agentId);
    if (!agent) return;
    const next = [...agentIds];
    next.splice(suggestedIndex(queueAgents, agent), 0, agent.id);
    setAgentIds(next);
  };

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

      {isLocked && (
        <Alert variant="light" color="gray" icon={<IconLock size={16} />} p="xs">
          <Text size="xs">{t.lockedNotice}</Text>
        </Alert>
      )}

      {preview && <PreviewNotice isPending={isPreviewPending} />}

      {!editing && !preview && <DescribeQueueBanner onOpen={onDone} />}

      <div>
        <Text size="sm" fw={500}>
          {t.agentsAndStops}
        </Text>
        <Text size="xs" c="dimmed" mb={8}>
          {isLocked ? t.lockedHint : t.hint}
        </Text>
        <SortableAgentList
          agents={queueAgents}
          onReorder={setAgentIds}
          onRemove={(id) => setAgentIds(agentIds.filter((a) => a !== id))}
          onEdit={(agentId) => openAgentEditor({ mode: 'edit', agentId })}
          isLocked={isLocked}
          stops={flowStops}
          rowNote={(agent) => (agent.id === resolver?.id && developer ? t.resolvesBlockers(developer.name) : undefined)}
          rowAction={(agent) =>
            hasResultApproval(agent.role) && (
              <ResultApprovalToggle
                agent={agent}
                flow={flow}
                isOpen={expandedAgentId === agent.id}
                onToggle={() => setExpandedAgentId(expandedAgentId === agent.id ? null : agent.id)}
              />
            )
          }
        />
        {orderProblem && (
          <Group gap={6} mt={8} wrap="nowrap" c="yellow">
            <IconAlertTriangle size={14} style={{ flexShrink: 0 }} />
            <Text size="xs">{orderProblem}</Text>
          </Group>
        )}
        {!isLocked && (
          <Group gap="xs" align="flex-end" wrap="nowrap" mt="sm">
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
      </div>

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
      {target && <QueueForm key={editing?.id ?? preview?.callId ?? 'new'} editing={editing} preview={preview} onDone={closeQueueEditor} />}
    </Modal>
  );
}
