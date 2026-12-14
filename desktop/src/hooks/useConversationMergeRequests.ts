import { useEffect } from 'react';

import { MERGE_REQUEST_POLL_MS } from '../config/mergeRequests';
import type { Run } from '../core/types';
import { selectMergeRequests, useMergeRequestStore } from '../stores/useMergeRequestStore';

/**
 * MRs da conversa para a barra e a aba: lê ao abrir a conversa, quando a execução muda de situação (uma entrega abre MRs)
 * e ao abrir a aba; com pipeline rodando, de novo a cada intervalo. `conversationId` nulo: conversa sem repositórios.
 */
export function useConversationMergeRequests(conversationId: string | null, run: Run | null, isPanelOpen: boolean) {
  const entry = useMergeRequestStore(selectMergeRequests(conversationId));
  const load = useMergeRequestStore((s) => s.load);
  const runSituation = run ? `${run.id}:${run.status}` : null;
  const isPipelineRunning = entry.result?.mergeRequests.some((mr) => mr.pipelineSignal === 'running') ?? false;

  useEffect(() => {
    if (conversationId) void load(conversationId);
  }, [conversationId, runSituation, load]);

  useEffect(() => {
    if (conversationId && isPanelOpen) void load(conversationId);
  }, [conversationId, isPanelOpen, load]);

  useEffect(() => {
    if (!conversationId || !isPipelineRunning) return;
    const timer = window.setInterval(() => void load(conversationId), MERGE_REQUEST_POLL_MS);
    return () => window.clearInterval(timer);
  }, [conversationId, isPipelineRunning, load]);

  return entry;
}
