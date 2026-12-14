import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import type { ConversationMergeRequests, JobAction, MergeRequestOverview, PipelineJob } from '../core/types';
import { errorMessage } from '../utils/errors';
import { mergeRequestActionKey, pipelineCommandKey } from '../utils/mergeRequests';

/** MRs de uma conversa como a última consulta ao GitLab trouxe. */
export interface MergeRequestsEntry {
  result: ConversationMergeRequests | null;
  /** Falha da consulta inteira (ex.: GitLab desconectado); a de um repositório vem em `result.errors`. */
  error: string | null;
  isLoading: boolean;
  loadedAt: number | null;
}

const EMPTY_ENTRY: MergeRequestsEntry = { result: null, error: null, isLoading: false, loadedAt: null };

interface MergeRequestState {
  byConversation: Record<string, MergeRequestsEntry>;
  /** Comando esperando o GitLab (chave de `pipelineCommandKey`); um por vez. */
  pendingKey: string | null;
  load: (conversationId: string) => Promise<void>;
  /** Dispara, roda de novo ou cancela o job e atualiza a aba. */
  runJob: (conversationId: string, mergeRequest: MergeRequestOverview, job: PipelineJob, action: JobAction) => Promise<void>;
  /** Inicia a primeira pipeline do MR e atualiza a aba. */
  startPipeline: (conversationId: string, mergeRequest: MergeRequestOverview) => Promise<void>;
  /** Marca o MR como rascunho ou pronto e atualiza a aba. */
  setDraft: (conversationId: string, mergeRequest: MergeRequestOverview, draft: boolean) => Promise<void>;
  /** Fecha o MR sem merge e atualiza a aba. */
  close: (conversationId: string, mergeRequest: MergeRequestOverview) => Promise<void>;
}

export const selectMergeRequests = (conversationId: string | null) => (s: MergeRequestState) =>
  (conversationId && s.byConversation[conversationId]) || EMPTY_ENTRY;

export const useMergeRequestStore = create<MergeRequestState>()((set, get) => {
  const patch = (conversationId: string, changes: Partial<MergeRequestsEntry>) =>
    set((s) => ({
      byConversation: { ...s.byConversation, [conversationId]: { ...(s.byConversation[conversationId] ?? EMPTY_ENTRY), ...changes } },
    }));
  const loaded = (conversationId: string, result: ConversationMergeRequests) =>
    patch(conversationId, { result, error: null, isLoading: false, loadedAt: Date.now() });
  /** Um comando por vez: o núcleo devolve a aba atualizada. */
  const command = async (conversationId: string, key: string, send: () => Promise<ConversationMergeRequests>) => {
    if (get().pendingKey) return;
    set({ pendingKey: key });
    try {
      loaded(conversationId, await send());
    } finally {
      set({ pendingKey: null });
    }
  };

  return {
    byConversation: {},
    pendingKey: null,
    load: async (conversationId) => {
      if (get().byConversation[conversationId]?.isLoading) return;
      patch(conversationId, { isLoading: true });
      try {
        loaded(conversationId, await coreClient.listMergeRequests(conversationId));
      } catch (error) {
        patch(conversationId, { error: errorMessage(error), isLoading: false, loadedAt: Date.now() });
      }
    },
    runJob: (conversationId, mergeRequest, job, action) =>
      command(conversationId, pipelineCommandKey(mergeRequest, job.id), () =>
        coreClient.runMergeRequestJob(conversationId, mergeRequest.project, mergeRequest.iid, job.id, action),
      ),
    startPipeline: (conversationId, mergeRequest) =>
      command(conversationId, pipelineCommandKey(mergeRequest, null), () =>
        coreClient.startMergeRequestPipeline(conversationId, mergeRequest.project, mergeRequest.iid),
      ),
    setDraft: (conversationId, mergeRequest, draft) =>
      command(conversationId, mergeRequestActionKey(mergeRequest, 'draft'), () =>
        coreClient.setMergeRequestDraft(conversationId, mergeRequest.project, mergeRequest.iid, draft),
      ),
    close: (conversationId, mergeRequest) =>
      command(conversationId, mergeRequestActionKey(mergeRequest, 'close'), () =>
        coreClient.closeMergeRequest(conversationId, mergeRequest.project, mergeRequest.iid),
      ),
  };
});
