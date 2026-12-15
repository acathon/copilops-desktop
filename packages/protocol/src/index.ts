// Public entry point of the CopilOps protocol package. Types and constants come
// from `generated.ts` (produced from the Rust crate); this file adds the typed
// command map and the request validation used by the Electron main process.
import {
  type Ack,
  type AgentListResult,
  type ExecutionListRequest,
  type ExecutionListResult,
  type TaskCreateRequest,
  type TaskListRequest,
  type TaskListResult,
  type TaskRequest,
  type TaskResult,
  type ApprovalDecideRequest,
  type ApprovalListRequest,
  type ApprovalListResult,
  type ApprovalResult,
  type FileListRequest,
  type FileListResult,
  type FileReadRequest,
  type FileReadResult,
  type FileWriteRequest,
  type FileWriteResult,
  type GitDiffRequest,
  type GitDiffResult,
  type GitStatusRequest,
  type GitStatusResult,
  type TerminalCancelRequest,
  type TerminalRunRequest,
  type TerminalRunResult,
  type Command,
  type ConversationCancelRequest,
  type ConversationCreateRequest,
  type ConversationGetRequest,
  type ConversationGetResult,
  type ConversationListRequest,
  type ConversationListResult,
  type ConversationResult,
  type CopilotGetStatusRequest,
  type CopilotStatus,
  type SendMessageRequest,
  type SendMessageResult,
  type EventsResyncRequest,
  type EventsResyncResult,
  type HandshakeRequest,
  type HandshakeResult,
  type ProjectCreateRequest,
  type ProjectCreateResult,
  type ProjectGetRequest,
  type ProjectGetResult,
  type ProjectListResult,
  type ProjectResult,
  type ProjectSetPinnedRequest,
  RENDERER_COMMANDS,
  type RendererCommand,
  type SettingsGetRequest,
  type SettingsGetResult,
  type SettingsSetRequest,
  type StatusResult,
} from './generated';

export * from './generated';

type Empty = Record<string, never>;

/** Request and result types for every command. */
export interface CommandMap {
  'app.handshake': { request: HandshakeRequest; result: HandshakeResult };
  'app.get_status': { request: Empty; result: StatusResult };
  'app.shutdown': { request: Empty; result: Ack };
  'events.resync': { request: EventsResyncRequest; result: EventsResyncResult };
  'project.list': { request: Empty; result: ProjectListResult };
  'project.create': { request: ProjectCreateRequest; result: ProjectCreateResult };
  'project.get': { request: ProjectGetRequest; result: ProjectGetResult };
  'project.set_pinned': { request: ProjectSetPinnedRequest; result: ProjectResult };
  'settings.get': { request: SettingsGetRequest; result: SettingsGetResult };
  'settings.set': { request: SettingsSetRequest; result: Ack };
  'copilot.get_status': { request: CopilotGetStatusRequest; result: CopilotStatus };
  'copilot.sign_in': { request: Empty; result: Ack };
  'conversation.create': { request: ConversationCreateRequest; result: ConversationResult };
  'conversation.list': { request: ConversationListRequest; result: ConversationListResult };
  'conversation.get': { request: ConversationGetRequest; result: ConversationGetResult };
  'conversation.send_message': { request: SendMessageRequest; result: SendMessageResult };
  'conversation.cancel': { request: ConversationCancelRequest; result: Ack };
  'approval.list': { request: ApprovalListRequest; result: ApprovalListResult };
  'approval.decide': { request: ApprovalDecideRequest; result: ApprovalResult };
  'git.status': { request: GitStatusRequest; result: GitStatusResult };
  'git.diff': { request: GitDiffRequest; result: GitDiffResult };
  'file.list': { request: FileListRequest; result: FileListResult };
  'file.read': { request: FileReadRequest; result: FileReadResult };
  'file.write': { request: FileWriteRequest; result: FileWriteResult };
  'terminal.run': { request: TerminalRunRequest; result: TerminalRunResult };
  'terminal.cancel': { request: TerminalCancelRequest; result: Ack };
  'agent.list': { request: Empty; result: AgentListResult };
  'execution.list': { request: ExecutionListRequest; result: ExecutionListResult };
  'task.list': { request: TaskListRequest; result: TaskListResult };
  'task.create': { request: TaskCreateRequest; result: TaskResult };
  'task.start': { request: TaskRequest; result: TaskResult };
  'task.cancel': { request: TaskRequest; result: TaskResult };
}

// Compile-time guard: CommandMap must cover exactly the commands the runtime exports.
type Missing = Exclude<Command, keyof CommandMap>;
type Extra = Exclude<keyof CommandMap, Command>;
export const COMMAND_MAP_IS_EXHAUSTIVE: [Missing, Extra] extends [never, never] ? true : never = true;

export type RequestOf<C extends Command> = CommandMap[C]['request'];
export type ResultOf<C extends Command> = CommandMap[C]['result'];

/** Structured error surfaced to the UI (mirrors the runtime's `ErrorData`). */
export interface ProtocolErrorInfo {
  code: number;
  message: string;
  errorCode: string;
  retryable: boolean;
  diagnosticRef?: string;
  fields?: { field: string; message: string }[];
}

/** Outcome of `window.copilops.request(...)` as seen by the renderer. */
export type RequestOutcome<T> = { ok: true; result: T } | { ok: false; error: ProtocolErrorInfo };

/** A request as sent by the renderer through the preload bridge. */
export interface RendererRequest {
  command: RendererCommand;
  payload: Record<string, unknown>;
  idempotencyKey?: string;
}

const MAX_IDEMPOTENCY_KEY_LENGTH = 128;

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

export function isRendererCommand(value: unknown): value is RendererCommand {
  return typeof value === 'string' && (RENDERER_COMMANDS as readonly string[]).includes(value);
}

/**
 * Validates the shape of a renderer request. Payload semantics are validated by
 * the runtime, which is authoritative; this only enforces the envelope and the
 * renderer command allowlist.
 */
export function parseRendererRequest(
  input: unknown,
): { ok: true; value: RendererRequest } | { ok: false; reason: string } {
  if (!isPlainObject(input)) return { ok: false, reason: 'request must be an object' };
  const allowed = new Set(['command', 'payload', 'idempotencyKey']);
  for (const key of Object.keys(input)) {
    if (!allowed.has(key)) return { ok: false, reason: `unexpected field '${key}'` };
  }
  const { command, payload, idempotencyKey } = input;
  if (!isRendererCommand(command)) return { ok: false, reason: 'command is not allowed' };
  if (payload !== undefined && payload !== null && !isPlainObject(payload)) {
    return { ok: false, reason: 'payload must be an object' };
  }
  if (
    idempotencyKey !== undefined &&
    (typeof idempotencyKey !== 'string' ||
      idempotencyKey.length === 0 ||
      idempotencyKey.length > MAX_IDEMPOTENCY_KEY_LENGTH)
  ) {
    return { ok: false, reason: 'idempotencyKey must be a non-empty string of at most 128 characters' };
  }
  return {
    ok: true,
    value: {
      command,
      payload: (payload as Record<string, unknown> | null | undefined) ?? {},
      ...(idempotencyKey === undefined ? {} : { idempotencyKey }),
    },
  };
}
