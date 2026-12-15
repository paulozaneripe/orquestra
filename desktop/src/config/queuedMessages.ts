import type { Message, RunStatus } from '../core/types';

/**
 * Por que as mensagens da fila não saem sozinhas agora:
 * - `busy`: a IA está respondendo (chat livre) ou a fila de agentes está rodando;
 * - `awaitingReply`: a última mensagem enviada ainda não tem resposta (ex.: a fila começando);
 * - `decision`: a execução parou esperando o usuário (plano, bloqueio, reprovação no limite);
 * - `interrupted`: a resposta foi interrompida;
 * - `failed`: a resposta falhou.
 * Nas três últimas, só o "Enviar agora" manda: a mensagem não vira, sem querer, a resposta ao plano ou ao bloqueio.
 */
export type QueuedMessagesHold = 'busy' | 'awaitingReply' | 'decision' | 'interrupted' | 'failed';

/** Execução que terminou bem (a mesma regra de "concluída" do núcleo, `Run::activity`): a próxima mensagem pode sair. */
const FINISHED_RUN_STATUSES: readonly RunStatus[] = ['approved', 'completed', 'delivered'];

/** O que segura as mensagens da fila; `null` quando a primeira pode sair. */
export function queuedMessagesHold(
  isBusy: boolean,
  runStatus: RunStatus | undefined,
  lastMessage: Message | undefined,
): QueuedMessagesHold | null {
  if (isBusy) return 'busy';
  if (lastMessage?.role === 'user') return 'awaitingReply';
  if (runStatus) {
    if (FINISHED_RUN_STATUSES.includes(runStatus)) return null;
    if (runStatus === 'running') return 'busy';
    if (runStatus === 'cancelled') return 'interrupted';
    if (runStatus === 'failed') return 'failed';
    return 'decision';
  }
  if (lastMessage?.status === 'cancelled') return 'interrupted';
  if (lastMessage?.status === 'error') return 'failed';
  return null;
}

/** Segura só até a resposta em andamento terminar: depois, as mensagens saem sozinhas. */
export const isWaitingForResponse = (hold: QueuedMessagesHold | null) => hold === 'busy' || hold === 'awaitingReply';
