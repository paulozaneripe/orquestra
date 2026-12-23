import { create } from 'zustand';
import type { RouteTurn, Run, RecoveryChoice } from '../core/types';
import { messages } from '../i18n';
import { useCoreStore } from './useCoreStore';

type Action = 'approvePlan' | 'discardPlan' | 'discardStep' | 'approveStep' | 'resume' | 'deliver' | 'dismiss' | RecoveryChoice;
type History = Record<string, RouteTurn[]>;
const key = (id: string) => 'orquestra.decisions.' + id;
const read = (id: string): History => {
  try {
    return JSON.parse(localStorage.getItem(key(id)) ?? '{}') ?? {};
  } catch {
    return {};
  }
};
// Somente recibos visuais de ações confirmadas. Nunca reproduzir um comando ao carregar.
export const useDecisionHistory = create<Record<string, History>>(() => ({}));
export function historyOf(id: string) {
  return useDecisionHistory.getState()[id] ?? read(id);
}
export function forgetDecisions(id: string) {
  const remaining = { ...useDecisionHistory.getState() };
  delete remaining[id];
  useDecisionHistory.setState(remaining, true);
  try {
    localStorage.removeItem(key(id));
  } catch {
    /* armazenamento indisponível */
  }
}

export function receiptFor(run: Run | null, action: Action): RouteTurn {
  const m = messages(),
    t = m.runs.actionStrip,
    s = m.runs.stepDecision,
    r = m.runs.recoveryDecision;
  const name = (id?: string) => useCoreStore.getState().agents.find((a) => a.id === id)?.name ?? m.runs.someAgent;
  const receipt = (question: string, answer: string, options: string[] = []) => ({ question, answer, options, clarification: false });
  switch (action) {
    case 'approvePlan':
    case 'discardPlan':
      return receipt(t.planReady, action === 'approvePlan' ? m.common.actions.approve : t.discard, [m.common.actions.approve, t.discard]);
    case 'approveStep':
    case 'discardStep':
      return receipt(s.hint(name(run?.awaitingStep?.agentId)), action === 'approveStep' ? s.approve : s.end, [s.approve, s.end]);
    case 'resume':
      return receipt(t.failedTitle(name(run?.agentIds[run.nextIndex])), m.common.actions.continue);
    case 'deliver':
      return run?.kind === 'delivery' ? receipt(t.retryTitle, t.publishAgain) : receipt(t.approvedTitle, t.publish);
    case 'dismiss':
      return receipt(t.blockerTitle, t.dismiss);
    default: {
      const p = run?.pendingRecovery;
      const title = p?.trouble === 'rejected' ? r.rejected(name(p.agentId)) : r.blocked(name(p?.agentId));
      const send = (id: string) => m.runs.decision.sendTo + ' ' + name(id);
      return receipt(title, action.kind === 'end' ? r.end : send(action.agentId), [...(p?.candidateIds.map(send) ?? []), r.end]);
    }
  }
}

/** Resposta pelo compositor: a mensagem seguinte já traz o balão do usuário. */
export function answeredInChat(run: Run | null): RouteTurn | null {
  const { actionStrip: t, stepDecision: s, recoveryDecision: r, someAgent } = messages().runs;
  const name = (id?: string) => useCoreStore.getState().agents.find((a) => a.id === id)?.name ?? someAgent;
  const turn = (question: string) => ({ question, answer: '', options: [], clarification: false });
  switch (run?.status) {
    case 'awaitingPlanApproval':
      return turn(t.planReady);
    case 'awaitingStepApproval':
      return turn(s.hint(name(run.awaitingStep?.agentId)));
    case 'awaitingRecovery': {
      const p = run.pendingRecovery;
      const title = p?.trouble === 'rejected' ? r.rejected(name(p.agentId)) : r.blocked(name(p?.agentId));
      return turn(p?.suggestion ? title + ' ' + r.suggests(name(p.suggestion.agentId)) : title);
    }
    case 'awaitingBlockerAnswer':
      return turn(t.blockerTitle);
    default:
      return null;
  }
}

export function recordDecision(id: string, messageId: string, turn: RouteTurn) {
  const history = historyOf(id);
  const updated = { ...history, [messageId]: [...(history[messageId] ?? []), turn] };
  useDecisionHistory.setState({ [id]: updated });
  try {
    localStorage.setItem(key(id), JSON.stringify(updated));
  } catch {
    /* O recibo continua na sessão. */
  }
}
