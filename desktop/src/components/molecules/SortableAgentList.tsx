import { ActionIcon, Group, Text, Tooltip } from '@mantine/core';
import { IconAlertTriangle, IconGripVertical, IconPencil } from '@tabler/icons-react';
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';

import type { AgentProfile } from '../../core/types';
import { useMessages } from '../../i18n';
import { RemoveIconButton } from '../atoms/RemoveIconButton';
import { agentEditLabel } from '../../utils/agents';
import { AgentIcon } from '../atoms/AgentIcon';
import classes from './SortableAgentList.module.css';

const ROW_HEIGHT = 32;
const ROW_GAP = 4;
const ROW_STRIDE = ROW_HEIGHT + ROW_GAP;

/** Setas do teclado movem o agente uma posição por vez. */
const KEY_STEPS: Record<string, number> = { ArrowUp: -1, ArrowDown: 1 };

const clamp = (value: number, max: number) => Math.min(Math.max(value, 0), max);

/** Topo de cada posição e a altura da lista. */
function listLayout(count: number) {
  const tops = Array.from({ length: count }, (_, index) => index * ROW_STRIDE);
  return { tops, height: Math.max(count * ROW_STRIDE - ROW_GAP, 0) };
}

const nearestIndex = (tops: number[], top: number) =>
  tops.reduce((best, candidate, index) => (Math.abs(candidate - top) < Math.abs(tops[best] - top) ? index : best), 0);

function moveItem(ids: string[], from: number, to: number) {
  const next = [...ids];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

interface SortableAgentListProps {
  /** Agentes na ordem atual. */
  agents: AgentProfile[];
  onReorder: (agentIds: string[]) => void;
  onRemove: (agentId: string) => void;
  /** Abre o editor do agente: tudo nos personalizados, só o LLM nos padrão. */
  onEdit: (agentId: string) => void;
  /** Composição travada (fila padrão): sem arrastar nem remover; o editor do agente continua. */
  isLocked?: boolean;
  /** O problema na ordem da fila: a linha do agente dele fica destacada, com o aviso ao lado do nome. */
  problem?: { agentId: string; message: string } | null;
}

interface DragState {
  agentId: string;
  top: number;
  /** Ordem do DOM congelada no início: se o React movesse o nó arrastado, o navegador perderia o arraste. */
  renderOrder: string[];
}

/** Lista reordenável (como faixas de uma playlist): arraste pela alça ou use as setas; os vizinhos abrem espaço. */
export function SortableAgentList({ agents, onReorder, onRemove, onEdit, isLocked = false, problem }: SortableAgentListProps) {
  const t = useMessages().runs.queueEditor;
  const listRef = useRef<HTMLDivElement>(null);
  const grabOffset = useRef(0);
  const [drag, setDragState] = useState<DragState | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const setDrag = (next: DragState | null) => {
    dragRef.current = next;
    setDragState(next);
  };
  const ids = agents.map((a) => a.id);
  const lastIndex = agents.length - 1;
  const layout = listLayout(agents.length);
  // Valores atuais para os ouvintes da janela, registrados uma vez por arraste.
  const latest = useRef({ ids, onReorder, tops: layout.tops });
  latest.current = { ids, onReorder, tops: layout.tops };
  const isDragging = drag !== null;

  const listTop = () => listRef.current?.getBoundingClientRect().top ?? 0;

  const startDrag = (event: PointerEvent<HTMLElement>, agentId: string, index: number) => {
    event.preventDefault();
    grabOffset.current = event.clientY - listTop() - layout.tops[index];
    setDrag({ agentId, top: layout.tops[index], renderOrder: ids });
  };

  // Movimento e soltura são ouvidos na janela: o arraste continua mesmo com o ponteiro fora da alça.
  useEffect(() => {
    if (!isDragging) return;
    const move = (event: globalThis.PointerEvent) => {
      const { ids: currentIds, onReorder: reorder, tops } = latest.current;
      const current = dragRef.current;
      if (!current) return;
      const top = clamp(event.clientY - listTop() - grabOffset.current, tops[tops.length - 1]);
      const from = currentIds.indexOf(current.agentId);
      const to = nearestIndex(tops, top);
      if (to !== from) reorder(moveItem(currentIds, from, to));
      dragRef.current = { ...current, top };
      setDragState(dragRef.current);
    };
    const end = () => {
      dragRef.current = null;
      setDragState(null);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    return () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
    };
  }, [isDragging]);

  const moveWithKeyboard = (event: KeyboardEvent<HTMLElement>, index: number) => {
    const step = KEY_STEPS[event.key];
    if (!step) return;
    event.preventDefault();
    const to = clamp(index + step, lastIndex);
    if (to !== index) onReorder(moveItem(ids, index, to));
  };

  return (
    <div ref={listRef} className={classes.list} style={{ height: layout.height }} data-testid="queue-agents">
      {(drag?.renderOrder ?? ids).map((agentId) => {
        const index = ids.indexOf(agentId);
        const agent = agents[index];
        if (!agent) return null;
        const isDragging = drag?.agentId === agent.id;
        const rowProblem = problem?.agentId === agent.id ? problem.message : undefined;
        return (
          <div
            key={agent.id}
            className={classes.row}
            style={{ top: isDragging ? drag.top : layout.tops[index], height: ROW_HEIGHT }}
            data-dragging={isDragging || undefined}
            data-problem={rowProblem ? true : undefined}
            data-testid={`queue-agent-${agent.id}`}
          >
            {!isLocked && (
              <span
                className={classes.grip}
                tabIndex={0}
                role="button"
                aria-label={t.moveAria(agent.name)}
                onPointerDown={(e) => startDrag(e, agent.id, index)}
                onKeyDown={(e) => moveWithKeyboard(e, index)}
              >
                <IconGripVertical size={16} />
              </span>
            )}
            <Text size="xs" c="dimmed" w={14} ta="right">
              {index + 1}
            </Text>
            <AgentIcon appearance={agent.appearance} size={22} />
            <Text size="sm" truncate="end">
              {agent.name}
            </Text>
            {rowProblem ? (
              <Tooltip label={rowProblem} multiline w={260} openDelay={200}>
                <Group gap={4} wrap="nowrap" c="yellow" style={{ flex: 1, minWidth: 0 }} data-testid="queue-agent-problem">
                  <IconAlertTriangle size={14} style={{ flexShrink: 0 }} />
                  <Text size="xs" truncate="end">
                    {rowProblem}
                  </Text>
                </Group>
              </Tooltip>
            ) : (
              <div style={{ flex: 1 }} />
            )}
            <Tooltip label={agentEditLabel(agent)} openDelay={300}>
              <ActionIcon
                variant="subtle"
                color="gray"
                size="sm"
                onClick={() => onEdit(agent.id)}
                aria-label={`${agentEditLabel(agent)}: ${agent.name}`}
              >
                <IconPencil size={14} />
              </ActionIcon>
            </Tooltip>
            {!isLocked && (
              <RemoveIconButton
                label={t.removeFromQueue}
                ariaLabel={t.removeFromQueueAria(agent.name)}
                onClick={() => onRemove(agent.id)}
              />
            )}
          </div>
        );
      })}
    </div>
  );
}
