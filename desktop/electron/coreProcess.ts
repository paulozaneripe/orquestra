import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { EventEmitter } from 'node:events';
import { existsSync } from 'node:fs';
import readline from 'node:readline';

import type { CoreStatus } from './ipc';

const REQUEST_TIMEOUT_MS = 30_000;
/** Pedidos que esperam a pessoa: o login no navegador tem até 10 minutos no núcleo. */
/** O teste de conexão confere o login, lê os modelos e espera a resposta do modelo (até 90 s no núcleo). */
const LONG_REQUEST_TIMEOUT_MS: Record<string, number> = { 'setup.signInProvider': 14 * 60_000, 'setup.testProvider': 4 * 60_000 };
const MAX_RESTARTS = 3;
const RESTART_DELAY_MS = 1_000;

interface PendingRequest {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
  timer: NodeJS.Timeout;
}

export interface CoreNotification {
  method: string;
  params: unknown;
}

/**
 * Gerencia o processo do núcleo Rust: spawn, requisições JSON-RPC por stdio,
 * eventos (notificações) e reinício automático limitado.
 */
export class CoreProcess extends EventEmitter {
  private child: ChildProcessWithoutNullStreams | null = null;
  private pending = new Map<number, PendingRequest>();
  private nextId = 1;
  private restarts = 0;
  private stopping = false;
  private currentStatus: CoreStatus = 'connecting';

  constructor(
    private readonly binaryPath: string,
    private readonly args: string[] = [],
  ) {
    super();
  }

  get status(): CoreStatus {
    return this.currentStatus;
  }

  start(): void {
    if (!existsSync(this.binaryPath)) {
      console.error(`[core] binário não encontrado: ${this.binaryPath}`);
      this.setStatus('offline');
      return;
    }
    this.setStatus('connecting');
    const child = spawn(this.binaryPath, this.args, { windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
    this.child = child;

    readline.createInterface({ input: child.stdout }).on('line', (line) => this.handleLine(line));
    readline.createInterface({ input: child.stderr }).on('line', (line) => console.log(line));

    child.on('spawn', () => {
      this.setStatus('online');
    });
    child.on('error', (error) => console.error('[core] falha ao iniciar:', error));
    child.on('exit', (code) => this.handleExit(code));
  }

  stop(): void {
    this.stopping = true;
    this.child?.stdin.end();
    this.child?.kill();
  }

  request(method: string, params?: unknown): Promise<unknown> {
    const child = this.child;
    if (!child || this.currentStatus !== 'online') return Promise.reject(new Error('Núcleo indisponível'));

    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Tempo esgotado aguardando '${method}'`));
      }, LONG_REQUEST_TIMEOUT_MS[method] ?? REQUEST_TIMEOUT_MS);
      this.pending.set(id, { resolve, reject, timer });
      child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
    });
  }

  private handleLine(line: string): void {
    let message: { id?: number; method?: string; params?: unknown; result?: unknown; error?: { message: string } };
    try {
      message = JSON.parse(line);
    } catch {
      console.error('[core] linha inválida no stdout:', line);
      return;
    }

    if (message.method) {
      this.emit('notification', { method: message.method, params: message.params } satisfies CoreNotification);
      return;
    }
    if (typeof message.id !== 'number') return;

    const pending = this.pending.get(message.id);
    if (!pending) return;
    this.pending.delete(message.id);
    clearTimeout(pending.timer);
    if (message.error) pending.reject(new Error(message.error.message));
    else pending.resolve(message.result);
  }

  private handleExit(code: number | null): void {
    console.warn(`[core] processo encerrado (código ${code})`);
    this.child = null;
    for (const [, pending] of this.pending) {
      clearTimeout(pending.timer);
      pending.reject(new Error('Núcleo encerrado'));
    }
    this.pending.clear();
    this.setStatus('offline');

    const canRestart = !this.stopping && this.restarts < MAX_RESTARTS;
    if (!canRestart) return;
    this.restarts++;
    setTimeout(() => this.start(), RESTART_DELAY_MS);
  }

  private setStatus(status: CoreStatus): void {
    this.currentStatus = status;
    this.emit('status', status);
  }
}
