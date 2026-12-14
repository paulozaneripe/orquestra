import { Alert, Button, Group, Modal, Select, Stack, Text } from '@mantine/core';
import { IconAlertTriangle, IconGitPullRequest, IconHandStop, IconLock, IconPlus, IconSparkles, IconTrash } from '@tabler/icons-react';
import { useEffect, useState, type FormEvent } from 'react';

import { DEFAULT_QUEUE_FLOW, PLAN_APPROVAL_ORDER, PUBLICATION_ORDER } from '../../config/queueFlow';
import type { AgentProfile, OrchestrationQueue, QueueFlow } from '../../core/types';
import { useSubmission } from '../../hooks/useSubmission';
import { useMessages, type Messages } from '../../i18n';
import { useChatStore } from '../../stores/useChatStore';
import { useCoreStore } from '../../stores/useCoreStore';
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

const flowOf = ({ planApproval, publication }: QueueFlow): QueueFlow => ({ planApproval, publication });
const sameFlow = (a: QueueFlow, b: QueueFlow) => a.planApproval === b.planApproval && a.publication === b.publication;

/**
 * Paradas da fila na linha do tempo do editor, sobre a ordem atual: a aprovação do plano logo depois do Planejador (sem
 * ele, não há plano) e a publicação logo antes do Publicador (sem ele, a fila não publica).
 */
function queueFlowStops(queueAgents: AgentProfile[], flow: QueueFlow, onChange: (flow: QueueFlow) => void, m: Messages): ListStop[] {
  const t = m.runs.queueFlow;
  const stops: ListStop[] = [];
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

interface QueueFormProps {
  editing: OrchestrationQueue | null;
  onDone: () => void;
}

function QueueForm({ editing, onDone }: QueueFormProps) {
  const m = useMessages();
  const t = m.runs.queueEditor;
  const agents = useCoreStore((s) => s.agents);
  const queues = useCoreStore((s) => s.queues);
  const { createQueue, updateQueue, setQueueFlow, deleteQueue, validateQueueOrder } = useCoreStore.getState();
  const openAgentEditor = useUiStore((s) => s.openAgentEditor);
  const defaultQueue = queues.find((q) => q.isBuiltIn);
  // Na fila padrão só muda onde ela para e espera o usuário: a composição é travada.
  const isLocked = editing?.isBuiltIn ?? false;

  // Uma fila nova parte da fila padrão.
  const [name, setName] = useState(editing?.name ?? '');
  const [agentIds, setAgentIds] = useState<string[]>(editing?.agentIds ?? defaultQueue?.agentIds ?? []);
  const [flow, setFlow] = useState<QueueFlow>(editing ? flowOf(editing) : DEFAULT_QUEUE_FLOW);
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
  const flowStops = queueFlowStops(queueAgents, flow, setFlow, m);
  const hasChanges = !editing || name.trim() !== editing.name || !sameIds(agentIds, editing.agentIds) || !sameFlow(flow, editing);
  const canSubmit = name.trim() !== '' && agentIds.length > 0 && !orderProblem && hasChanges;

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
    if (editing && isLocked) return void run(() => setQueueFlow(editing.id, flow));
    const draft = { name, agentIds, ...flow };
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

      {!editing && <DescribeQueueBanner onOpen={onDone} />}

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
            {editing ? m.common.actions.save : t.createQueue}
          </Button>
        </Group>
      </Group>
    </Stack>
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

/** Criação e edição de filas. Na padrão, a composição é travada e só muda como a fila anda. */
export function QueueEditorModal() {
  const t = useMessages().runs.queueEditor;
  const target = useUiStore((s) => s.queueEditor);
  const closeQueueEditor = useUiStore((s) => s.closeQueueEditor);
  const queues = useCoreStore((s) => s.queues);
  const isStackedEditorOpen = useUiStore(selectIsStackedEditorOpen);
  const editing = target?.mode === 'edit' ? (queues.find((q) => q.id === target.queueId) ?? null) : null;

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
      aria-label={editing ? t.editAria(editing.name) : t.createAria}
      size={620}
      radius="lg"
      centered
      overlayProps={{ backgroundOpacity: 0.55, blur: 2 }}
    >
      {target && <QueueForm key={editing?.id ?? 'new'} editing={editing} onDone={closeQueueEditor} />}
    </Modal>
  );
}
