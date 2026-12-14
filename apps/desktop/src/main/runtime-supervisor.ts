// Owns the copilops-runtime child process: spawn, handshake, request/response
// correlation, timeouts, crash restarts with backoff, and graceful shutdown.
// Deliberately free of `electron` imports so it can be tested in plain Node.
import { type ChildProcessWithoutNullStreams, spawn } from 'node:child_process';
import { randomBytes, randomUUID } from 'node:crypto';
import { EventEmitter } from 'node:events';
import {
  type Command,
  type EventEnvelope,
  MAX_MESSAGE_BYTES,
  PROTOCOL_VERSION,
  type ProtocolErrorInfo,
  type RequestOutcome,
} from '@copilops/protocol';
import type { RuntimeState, RuntimeStateInfo } from '../shared/bridge';
import { LineSplitter } from './line-splitter';

export type LogLevel = 'debug' | 'info' | 'warn' | 'error';
export type Logger = (level: LogLevel, message: string) => void;

export interface SupervisorOptions {
  binaryPath: string;
  dataDir: string;
  clientVersion: string;
  logger?: Logger;
  requestTimeoutMs?: number;
  handshakeTimeoutMs?: number;
  shutdownTimeoutMs?: number;
  /** Restarts allowed before giving up (counter resets after a stable period). */
  maxRestarts?: number;
  stableAfterMs?: number;
  /** Extra environment variables (tests only). */
  extraEnv?: Record<string, string>;
}

interface Pending {
  resolve: (outcome: RequestOutcome<unknown>) => void;
  timer: NodeJS.Timeout;
}

/** Variables the runtime may inherit; everything else (tokens, NODE_OPTIONS, ELECTRON_*) is dropped. */
const ENV_ALLOWLIST = [
  'SystemRoot',
  'SYSTEMROOT',
  'windir',
  'TEMP',
  'TMP',
  'APPDATA',
  'LOCALAPPDATA',
  'USERPROFILE',
  'HOMEDRIVE',
  'HOMEPATH',
  'PATH',
  'PATHEXT',
  'COMSPEC',
  'NUMBER_OF_PROCESSORS',
  'PROCESSOR_ARCHITECTURE',
  'COPILOPS_LOG',
];

export function sanitizedEnv(source: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = {};
  for (const key of ENV_ALLOWLIST) {
    const value = source[key];
    if (value !== undefined) env[key] = value;
  }
  return env;
}

function failure(errorCode: string, message: string, retryable: boolean, code = -32050): RequestOutcome<never> {
  return { ok: false, error: { code, message, errorCode, retryable } };
}

interface RpcErrorPayload {
  code?: unknown;
  message?: unknown;
  data?: { error_code?: unknown; retryable?: unknown; diagnostic_ref?: unknown; fields?: unknown };
}

function toErrorInfo(raw: RpcErrorPayload): ProtocolErrorInfo {
  const data = raw.data ?? {};
  const info: ProtocolErrorInfo = {
    code: typeof raw.code === 'number' ? raw.code : -32603,
    message: typeof raw.message === 'string' ? raw.message : 'Unknown runtime error',
    errorCode: typeof data.error_code === 'string' ? data.error_code : 'runtime.unknown',
    retryable: data.retryable === true,
  };
  if (typeof data.diagnostic_ref === 'string') info.diagnosticRef = data.diagnostic_ref;
  if (Array.isArray(data.fields)) {
    info.fields = data.fields
      .filter((f): f is { field: string; message: string } =>
        typeof f === 'object' && f !== null && typeof f.field === 'string' && typeof f.message === 'string',
      )
      .map(({ field, message }) => ({ field, message }));
  }
  return info;
}

export class RuntimeSupervisor extends EventEmitter<{
  state: [RuntimeStateInfo];
  event: [EventEnvelope];
}> {
  private child: ChildProcessWithoutNullStreams | undefined;
  private readonly pending = new Map<string, Pending>();
  private info: RuntimeStateInfo = { state: 'stopped' };
  private stopping = false;
  private restarts = 0;
  private connectedAt = 0;
  private restartTimer: NodeJS.Timeout | undefined;
  private readonly opts: Required<Omit<SupervisorOptions, 'logger' | 'extraEnv'>> &
    Pick<SupervisorOptions, 'extraEnv'> & { logger: Logger };

  constructor(options: SupervisorOptions) {
    super();
    this.opts = {
      requestTimeoutMs: 30_000,
      handshakeTimeoutMs: 10_000,
      shutdownTimeoutMs: 3_000,
      maxRestarts: 5,
      stableAfterMs: 30_000,
      logger: () => {},
      ...options,
    };
  }

  get state(): RuntimeStateInfo {
    return this.info;
  }

  /** PID of the current runtime process, if any (diagnostics and tests). */
  get pid(): number | undefined {
    return this.child?.pid;
  }

  async start(): Promise<void> {
    this.stopping = false;
    await this.launch();
  }

  /** Sends a command to the runtime. Never throws: failures are structured outcomes. */
  request(
    command: Command,
    payload: unknown,
    options: { idempotencyKey?: string; timeoutMs?: number; allowBeforeConnected?: boolean } = {},
  ): Promise<RequestOutcome<unknown>> {
    const child = this.child;
    if (!child || (this.info.state !== 'connected' && !options.allowBeforeConnected)) {
      return Promise.resolve(failure('runtime.unavailable', 'The runtime is not connected', true));
    }
    const id = randomUUID();
    const params: Record<string, unknown> = { protocol_version: PROTOCOL_VERSION, payload: payload ?? {} };
    if (options.idempotencyKey) params.idempotency_key = options.idempotencyKey;
    const line = JSON.stringify({ jsonrpc: '2.0', id, method: command, params });
    if (Buffer.byteLength(line, 'utf8') > MAX_MESSAGE_BYTES) {
      return Promise.resolve(failure('protocol.message_too_large', 'Request is too large', false, -32005));
    }
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        resolve(failure('runtime.timeout', `The runtime did not answer '${command}' in time`, true));
      }, options.timeoutMs ?? this.opts.requestTimeoutMs);
      this.pending.set(id, { resolve, timer });
      child.stdin.write(`${line}\n`);
    });
  }

  /** Graceful shutdown: app.shutdown, bounded wait, then kill. */
  async stop(): Promise<void> {
    this.stopping = true;
    clearTimeout(this.restartTimer);
    const child = this.child;
    if (!child) {
      this.setState('stopped');
      return;
    }
    const exited = new Promise<void>((resolve) => child.once('exit', () => resolve()));
    if (this.info.state === 'connected') {
      await this.request('app.shutdown', {}, { timeoutMs: this.opts.shutdownTimeoutMs });
    }
    child.stdin.end();
    const timedOut = await Promise.race([
      exited.then(() => false),
      new Promise<boolean>((resolve) => setTimeout(() => resolve(true), this.opts.shutdownTimeoutMs)),
    ]);
    if (timedOut) {
      this.opts.logger('warn', 'runtime did not exit in time; terminating');
      child.kill();
      await exited;
    }
    this.setState('stopped');
  }

  private setState(state: RuntimeState, detail?: string): void {
    this.info = detail === undefined ? { state } : { state, detail };
    this.emit('state', this.info);
  }

  private async launch(): Promise<void> {
    this.setState(this.restarts === 0 ? 'starting' : 'reconnecting');
    let child: ChildProcessWithoutNullStreams;
    try {
      child = spawn(this.opts.binaryPath, ['--data-dir', this.opts.dataDir], {
        stdio: ['pipe', 'pipe', 'pipe'],
        windowsHide: true,
        shell: false,
        env: { ...sanitizedEnv(process.env), ...this.opts.extraEnv },
      });
    } catch (error) {
      this.handleExit(`spawn failed: ${(error as Error).message}`);
      return;
    }
    this.child = child;
    const splitter = new LineSplitter(MAX_MESSAGE_BYTES * 2);
    child.stdout.on('data', (chunk: Buffer) => {
      let lines: string[];
      try {
        lines = splitter.push(chunk);
      } catch (error) {
        this.opts.logger('error', `protocol violation from runtime: ${(error as Error).message}`);
        child.kill();
        return;
      }
      for (const line of lines) this.handleLine(line);
    });
    child.stderr.on('data', (chunk: Buffer) => {
      for (const line of chunk.toString('utf8').split(/\r?\n/)) {
        if (line.trim()) this.opts.logger('info', `[runtime] ${line}`);
      }
    });
    // `error` (e.g. ENOENT) may fire without `exit`, or both may fire: handle the end once.
    let ended = false;
    const onEnd = (reason: string) => {
      if (ended) return;
      ended = true;
      if (this.child === child) this.child = undefined;
      this.handleExit(reason);
    };
    child.once('error', (error) => onEnd(`runtime process error: ${error.message}`));
    child.once('exit', (code, signal) => onEnd(`runtime exited (code ${code ?? 'null'}, signal ${signal ?? 'none'})`));
    // Writes to a dead process fail with EPIPE; the exit handling above reports it.
    child.stdin.on('error', (error) => this.opts.logger('debug', `runtime stdin: ${error.message}`));

    const nonce = randomBytes(16).toString('hex');
    const outcome = await this.request(
      'app.handshake',
      { protocol_versions: [PROTOCOL_VERSION], client: 'electron-main', client_version: this.opts.clientVersion, nonce },
      { timeoutMs: this.opts.handshakeTimeoutMs, allowBeforeConnected: true },
    );
    if (this.child !== child) return; // exited during the handshake
    const result = outcome.ok ? (outcome.result as { nonce?: unknown; runtime_version?: unknown }) : undefined;
    if (!result || result.nonce !== nonce) {
      this.opts.logger('error', `handshake failed: ${outcome.ok ? 'nonce mismatch' : outcome.error.message}`);
      child.kill();
      return;
    }
    this.connectedAt = Date.now();
    this.opts.logger('info', `runtime connected (pid ${child.pid}, version ${String(result.runtime_version)})`);
    this.setState('connected');
  }

  private handleLine(line: string): void {
    let message: { id?: unknown; method?: unknown; params?: unknown; result?: unknown; error?: unknown };
    try {
      message = JSON.parse(line);
    } catch {
      this.opts.logger('warn', 'ignoring non-JSON line from runtime');
      return;
    }
    if (message.method === 'event') {
      this.emit('event', message.params as EventEnvelope);
      return;
    }
    if (typeof message.id !== 'string') {
      this.opts.logger('warn', 'runtime response without id');
      return;
    }
    const pending = this.pending.get(message.id);
    if (!pending) return;
    this.pending.delete(message.id);
    clearTimeout(pending.timer);
    pending.resolve(
      message.error !== undefined
        ? { ok: false, error: toErrorInfo(message.error as RpcErrorPayload) }
        : { ok: true, result: message.result },
    );
  }

  private handleExit(reason: string): void {
    for (const [id, pending] of this.pending) {
      clearTimeout(pending.timer);
      pending.resolve(failure('runtime.disconnected', 'The runtime disconnected', true));
      this.pending.delete(id);
    }
    if (this.stopping) return;
    this.opts.logger('warn', reason);
    if (this.connectedAt && Date.now() - this.connectedAt > this.opts.stableAfterMs) this.restarts = 0;
    this.connectedAt = 0;
    if (this.restarts >= this.opts.maxRestarts) {
      this.setState('failed', 'The runtime keeps stopping. Restart CopilOps Desktop; see logs for details.');
      return;
    }
    const delay = Math.min(500 * 2 ** this.restarts, 10_000);
    this.restarts += 1;
    this.setState('reconnecting', reason);
    this.restartTimer = setTimeout(() => void this.launch(), delay);
  }
}
