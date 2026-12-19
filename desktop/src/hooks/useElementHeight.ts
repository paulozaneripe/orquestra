import { useCallback, useEffect, useState } from 'react';

/**
 * Altura de um elemento, acompanhada enquanto ele muda de tamanho. O ref é de função: o elemento passa a ser observado
 * assim que monta, mesmo quando aparece depois (o `useElementSize` do Mantine só percebe na renderização seguinte, que pode
 * não vir — a conversa aberta parada ficava sem o espaço do campo de mensagem).
 */
export function useElementHeight<T extends HTMLElement>() {
  const [element, setElement] = useState<T | null>(null);
  const [height, setHeight] = useState(0);
  const ref = useCallback((node: T | null) => setElement(node), []);

  useEffect(() => {
    if (!element) return void setHeight(0);
    setHeight(element.getBoundingClientRect().height);
    const observer = new ResizeObserver(([entry]) => setHeight(entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height));
    observer.observe(element);
    return () => observer.disconnect();
  }, [element]);

  return { ref, height, element };
}
