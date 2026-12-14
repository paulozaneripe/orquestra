import type { ModelInfo } from '../core/types';

export interface ModelFamily {
  name: string;
  models: ModelInfo[];
}

/** Agrupa pela família que o núcleo definiu, mantendo a ordem em que os modelos vieram (mais novos primeiro). */
export function groupModelsByFamily(models: ModelInfo[]): ModelFamily[] {
  const families = new Map<string, ModelInfo[]>();
  for (const model of models) families.set(model.family, [...(families.get(model.family) ?? []), model]);
  return [...families].map(([name, members]) => ({ name, models: members }));
}

/** Rótulo curto de um modelo dentro da família (o nome inteiro quando não há versão). */
export const modelVersionLabel = (model: ModelInfo) => model.version || model.name;
