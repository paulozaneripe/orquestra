import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { ChangesRange } from '../core/types';
import { isWholeBranch } from '../utils/changesRange';
import { createConversationResourceStore } from './conversationResource';

interface ChangesRangeState {
  /** Intervalo escolhido por conversa e projeto; sem escolha, da base até a versão atual. Só na memória. */
  byConversation: Record<string, Record<string, ChangesRange>>;
}

const useChangesRangeStore = create<ChangesRangeState>()(() => ({ byConversation: {} }));

const rangesOf = (conversationId: string) => useChangesRangeStore.getState().byConversation[conversationId] ?? {};

/** Aba Alterações: o diff de cada repositório da conversa, no intervalo escolhido, como a última leitura trouxe. */
export const useChangesStore = createConversationResourceStore((conversationId) =>
  coreClient.listChanges(conversationId, rangesOf(conversationId)),
);

/** O intervalo escolhido num projeto da conversa (o diff na tela pode ainda ser o anterior, até a leitura voltar). */
export const useChosenChangesRange = (conversationId: string, project: string): ChangesRange | undefined =>
  useChangesRangeStore((s) => s.byConversation[conversationId]?.[project]);

/** Escolhe o intervalo do diff de um projeto e lê as alterações de novo. */
export function chooseChangesRange(conversationId: string, project: string, range: ChangesRange) {
  useChangesRangeStore.setState((s) => {
    const ranges = { ...(s.byConversation[conversationId] ?? {}) };
    if (isWholeBranch(range)) delete ranges[project];
    else ranges[project] = range;
    return { byConversation: { ...s.byConversation, [conversationId]: ranges } };
  });
  useChangesStore.getState().reload(conversationId);
}
