// Contract between the preload bridge (window.copilops) and the main process.
// Shared by main, preload and renderer; contains no runtime dependencies.
import type {
  EventEnvelope,
  RendererCommand,
  RequestOf,
  RequestOutcome,
  ResultOf,
} from '@copilops/protocol';

/** IPC channel names. The main process registers handlers for exactly these. */
export const IPC = {
  request: 'copilops:request',
  selectDirectory: 'copilops:select-directory',
  selectFiles: 'copilops:select-files',
  getRuntimeState: 'copilops:get-runtime-state',
  setTheme: 'copilops:set-theme',
  event: 'copilops:event',
} as const;

/** Files the picker returns at once (the runtime accepts at most 5 per message). */
export const MAX_SELECTED_FILES = 5;

export type ThemeName = 'dark' | 'light';
export const THEMES: readonly ThemeName[] = ['dark', 'light'];

export type RuntimeState = 'starting' | 'connected' | 'reconnecting' | 'stopped' | 'failed';

export interface RuntimeStateInfo {
  state: RuntimeState;
  /** Human-readable reason for `reconnecting` / `failed`. */
  detail?: string;
}

/** Messages pushed from main to the renderer on the `copilops:event` channel. */
export type ShellMessage =
  | { kind: 'runtime-state'; info: RuntimeStateInfo }
  | { kind: 'runtime-event'; event: EventEnvelope };

export interface RequestOptions {
  idempotencyKey?: string;
}

/** The API exposed to the renderer as `window.copilops`. */
export interface CopilopsBridge {
  request<C extends RendererCommand>(
    command: C,
    payload: RequestOf<C>,
    options?: RequestOptions,
  ): Promise<RequestOutcome<ResultOf<C>>>;
  /** Opens the native folder picker; resolves to the chosen absolute path or null. */
  selectDirectory(): Promise<string | null>;
  /**
   * Opens the native file picker in `defaultPath` and resolves to the chosen
   * absolute paths (at most MAX_SELECTED_FILES; empty when cancelled). The
   * runtime still checks every path against the conversation's project.
   */
  selectFiles(defaultPath?: string): Promise<string[]>;
  getRuntimeState(): Promise<RuntimeStateInfo>;
  /** Matches native window chrome (caption buttons, background) to the UI theme. */
  setTheme(theme: ThemeName): Promise<void>;
  /** Subscribes to shell messages; returns an unsubscribe function. */
  onMessage(listener: (message: ShellMessage) => void): () => void;
}
