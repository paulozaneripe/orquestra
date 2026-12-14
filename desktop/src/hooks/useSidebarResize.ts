import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from 'react';

import { clampSidebarWidth, SIDEBAR_WIDTH } from '../config/layout';

/** Passo das setas do teclado na alça. */
const KEYBOARD_STEP = 16;

/**
 * Arraste da borda da barra lateral. Durante o arraste a largura fica só na tela; ao soltar é entregue a `onCommit`
 * (que grava). O movimento é ouvido na janela inteira: o mouse pode sair da alça (ou passar por cima do chat) sem perder
 * o arraste. Duplo clique volta à largura padrão; com foco na alça, as setas ajustam.
 */
export function useSidebarResize(width: number, onCommit: (width: number) => void) {
  const [draggingWidth, setDraggingWidth] = useState<number | null>(null);
  const isDragging = draggingWidth !== null;
  const start = useRef({ x: 0, width });
  const latestWidth = useRef(width);
  const commit = useRef(onCommit);
  commit.current = onCommit;

  useEffect(() => {
    if (!isDragging) return;
    const move = (event: PointerEvent) => {
      latestWidth.current = clampSidebarWidth(start.current.width + event.clientX - start.current.x);
      setDraggingWidth(latestWidth.current);
    };
    const end = () => {
      commit.current(latestWidth.current);
      setDraggingWidth(null);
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

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    start.current = { x: event.clientX, width };
    latestWidth.current = width;
    setDraggingWidth(width);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowLeft: -KEYBOARD_STEP, ArrowRight: KEYBOARD_STEP }[event.key];
    if (!step) return;
    event.preventDefault();
    onCommit(clampSidebarWidth(width + step));
  };

  return {
    width: draggingWidth ?? width,
    isResizing: isDragging,
    handleProps: { onPointerDown, onKeyDown, onDoubleClick: () => onCommit(SIDEBAR_WIDTH.default) },
  };
}
