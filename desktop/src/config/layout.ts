/** Largura da barra lateral em pixels: a padrão e os limites do arraste (fora deles a lista ou o chat ficariam espremidos). */
export const SIDEBAR_WIDTH = { default: 264, min: 220, max: 420 } as const;

export const clampSidebarWidth = (width: number) => Math.round(Math.min(SIDEBAR_WIDTH.max, Math.max(SIDEBAR_WIDTH.min, width)));
