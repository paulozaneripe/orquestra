import { ActionIcon, Text, Tooltip } from '@mantine/core';
import { IconGripVertical, IconPencil } from '@tabler/icons-react';
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react';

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

/** Bloco fixo entre dois agentes (ex.: onde a fila para e espera o usuário), preso a uma posição da ordem atual. */
export interface ListStop {
  key: string;
  /** Fica logo depois do agente nesta posição. */
  afterIndex: number;
  /** Altura do bloco, já com o espaço até o próximo agente. */
  height: number;
  node: ReactNode;
}

/** Topo de cada posição e de cada bloco: as linhas mais os blocos entre elas, na ordem em que vieram. */
function listLayout(count: number, stops: ListStop[]) {
  const tops: number[] = [];
  const stopTops = new Map<string, number>();
  let y = 0;
  for (let index = 0; index < count; index++) {
    tops.push(y);
    y += ROW_STRIDE;
    for (const stop of stops.filter((s) => s.afterIndex === index)) {
      stopTops.set(stop.key, y);
      y += stop.height;
    }
  }
  return { tops, stopTops, height: Math.max(y - ROW_GAP, 0) };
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
  /** Blocos entre os agentes, calculados sobre a ordem atual: acompanham o agente enquanto ele é arrastado. */
  stops?: ListStop[];
  /** Observação curta ao lado do nome (ex.: quem resolve os bloqueios). */
  rowNote?: (agent: AgentProfile) => string | undefined;
  /** Controle no fim da linha, antes de editar (ex.: a aprovação do resultado do agente, que abre a parada dele). */
  rowAction?: (agent: AgentProfile) => ReactNode;
}

interface DragState {
  agentId: string;
  top: number;
  /** Ordem do DOM congelada no início: se o React movesse o nó arrastado, o navegador perderia o arraste. */
  renderOrder: string[];
}

/** Lista reordenável (como faixas de uma playlist): arraste pela alça ou use as setas; os vizinhos abrem espaço. */
export function SortableAgentList({
  agents,
  onReorder,
  onRemove,
  onEdit,
  isLocked = false,
  stops = [],
  rowNote,
  rowAction,
}: SortableAgentListProps) {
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
  const layout = listLayout(agents.length, stops);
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
      {stops.map((stop) => (
        <div key={stop.key} className={classes.stop} style={{ top: layout.stopTops.get(stop.key), height: stop.height - ROW_GAP }}>
          {stop.node}
        </div>
      ))}
      {(drag?.renderOrder ?? ids).map((agentId) => {
        const index = ids.indexOf(agentId);
        const agent = agents[index];
        if (!agent) return null;
        const isDragging = drag?.agentId === agent.id;
        const note = rowNote?.(agent);
        return (
          <div
            key={agent.id}
            className={classes.row}
            style={{ top: isDragging ? drag.top : layout.tops[index], height: ROW_HEIGHT }}
            data-dragging={isDragging || undefined}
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
            <Text size="xs" c="dimmed" truncate="end" style={{ flex: 1 }}>
              {note}
            </Text>
            {rowAction?.(agent)}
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
