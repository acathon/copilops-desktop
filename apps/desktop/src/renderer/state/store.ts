// Application state for the renderer. Server state comes only from the runtime
// protocol; UI preferences are persisted through `settings.*` commands.
import type {
  AgentDefinition,
  Approval,
  ApprovalDecision,
  Conversation,
  CopilotStatus,
  EventEnvelope,
  Execution,
  ExecutionMode,
  FileListResult,
  FileReadResult,
  FileWriteResult,
  FilesChangedPayload,
  GitDiffResult,
  GitStatusResult,
  Task,
  TaskCreateRequest,
  TerminalExitedPayload,
  TerminalOutputPayload,
  ToolActivity,
  ToolActivityPayload,
  MessageAddedPayload,
  MessageDeltaPayload,
  Message,
  Project,
  ProjectCreateRequest,
  ProjectCreateResult,
  ProjectGetResult,
  ProtocolErrorInfo,
  RequestOutcome,
  StatusResult,
} from '@copilops/protocol';
import { createContext, useContext, useSyncExternalStore } from 'react';
import type { CopilopsBridge, RuntimeStateInfo, ShellMessage, ThemeName } from '../../shared/bridge';
import { DEFAULT_LAYOUT, type Layout, normalizeLayout, restoreTabs } from './layout';

/** Work: general conversations without a project. Code: project-aware conversations. */
export type Mode = 'work' | 'code';
/** Navigation destinations other than the conversation surface. */
export type Page = 'projects' | 'library' | 'agents' | 'tasks' | 'integrations' | 'skills';
export const PAGES: readonly Page[] = ['projects', 'library', 'agents', 'tasks', 'integrations', 'skills'];

/** One entry of the back / forward history. */
export interface Location {
  mode: Mode;
  page: Page | null;
  projectId: string | null;
  conversationId: string | null;
}

export interface StreamingView {
  turnId: string;
  /** Text streamed so far. */
  content: string;
  /** Tool calls made so far in this turn. */
  activity: ToolActivity[];
}

export interface ConversationView {
  messages: Message[];
  streaming: StreamingView | null;
  loaded: boolean;
}

/** A command the user ran in a project's terminal. */
export interface TerminalRun {
  id: string;
  projectId: string;
  command: string;
  output: string;
  running: boolean;
  exitCode: number | null;
  cancelled: boolean;
}

/** Per-project setting holding the user's instructions for the agent. */
export const INSTRUCTIONS_KEY = 'project.instructions';
/** Global limit of delegated agents working at once (read by the runtime's scheduler). */
export const MAX_CONCURRENT_KEY = 'orchestration.max_concurrent';
export const DEFAULT_MAX_CONCURRENT = 3;
const EXECUTION_LIMIT = 100;
const MAX_TERMINAL_OUTPUT = 200_000;

function upsertActivity(list: ToolActivity[], activity: ToolActivity): ToolActivity[] {
  return list.some((a) => a.id === activity.id) ? list.map((a) => (a.id === activity.id ? activity : a)) : [...list, activity];
}

export interface AppState {
  runtime: RuntimeStateInfo;
  status: StatusResult | null;
  projects: Project[];
  projectsLoaded: boolean;
  openProjectIds: string[];
  activeProjectId: string | null;
  layout: Layout;
  lastSeq: number;
  theme: ThemeName;
  copilot: CopilotStatus | null;
  signingIn: boolean;
  mode: Mode;
  page: Page | null;
  /** Every known conversation, most recently updated first. */
  conversationList: Conversation[];
  activeConversationByProject: Record<string, string | null>;
  activeWorkConversationId: string | null;
  conversations: Record<string, ConversationView>;
  history: { back: Location[]; forward: Location[] };
  /** Why the last message could not be sent; cleared on the next send or navigation. */
  sendError: string | null;
  /** Approvals by id: pending ones and those decided in this session. */
  approvals: Record<string, Approval>;
  /** Bumped when files of a project change through CopilOps (panels refresh). */
  filesVersion: Record<string, number>;
  terminalRuns: TerminalRun[];
  agents: AgentDefinition[];
  tasks: Task[];
  /** Recent agent runs, newest first. */
  executions: Execution[];
  /** How many delegated agents may work at the same time. */
  maxConcurrent: number;
  /** The file open in the editor, if any. */
  openFile: { projectId: string; path: string } | null;
}

/** Unsent composer text by context key (see `composerKey`). */
export const drafts = new Map<string, string>();

/** The composer context: the open conversation, or the home screen of a mode / project. */
export function composerKey(state: AppState): string {
  const conversationId = currentConversationId(state);
  if (conversationId) return conversationId;
  return state.mode === 'work' ? 'work:new' : `code:${state.activeProjectId ?? 'none'}:new`;
}

export const SETTINGS_SCOPE = 'global';
export const LAYOUT_KEY = 'ui.layout';
export const TABS_KEY = 'ui.open_projects';
export const THEME_KEY = 'ui.theme';
export const MODE_KEY = 'ui.mode';
export const PERSIST_DELAY_MS = 300;
const LIST_LIMIT = 200;
const HISTORY_LIMIT = 50;

interface Timers {
  setTimeout: (fn: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
}

const defaultTimers: Timers = {
  setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  clearTimeout: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
};

const emptyView = (): ConversationView => ({ messages: [], streaming: null, loaded: false });

function byRecency(a: Conversation, b: Conversation): number {
  return b.updated_at.localeCompare(a.updated_at) || b.id.localeCompare(a.id);
}

/** Merges conversations into a list, newest copy of each id wins. */
export function mergeConversations(list: Conversation[], incoming: Conversation[]): Conversation[] {
  const byId = new Map(list.map((c) => [c.id, c]));
  for (const c of incoming) byId.set(c.id, c);
  return [...byId.values()].sort(byRecency);
}

/** The user's conversations: without the agents' working conversations. */
export function chats(state: AppState): Conversation[] {
  return state.conversationList.filter((c) => !c.task_id);
}

export function conversationsOfProject(state: AppState, projectId: string): Conversation[] {
  return chats(state).filter((c) => c.project_id === projectId);
}

export function workConversations(state: AppState): Conversation[] {
  return chats(state).filter((c) => c.session_type === 'work');
}

/** The conversation shown for the current mode, or null on the home screen. */
export function currentConversationId(state: AppState): string | null {
  if (state.mode === 'work') return state.activeWorkConversationId;
  return state.activeProjectId ? (state.activeConversationByProject[state.activeProjectId] ?? null) : null;
}

/** Conversations with an assistant turn in progress. */
export function activeTurns(state: AppState): { conversation: Conversation; content: string }[] {
  return state.conversationList.flatMap((conversation) => {
    const streaming = state.conversations[conversation.id]?.streaming;
    return streaming ? [{ conversation, content: streaming.content }] : [];
  });
}

/** Agent operations waiting for the user's decision, oldest first. */
export function pendingApprovals(state: AppState): Approval[] {
  return Object.values(state.approvals)
    .filter((a) => a.status === 'pending')
    .sort((a, b) => a.created_at.localeCompare(b.created_at));
}

/** Projects ordered by their latest conversation, then by creation. */
export function projectsByRecency(state: AppState): Project[] {
  const latest = new Map<string, string>();
  for (const c of state.conversationList) {
    if (c.project_id && !latest.has(c.project_id)) latest.set(c.project_id, c.updated_at);
  }
  const key = (p: Project) => latest.get(p.id) ?? p.created_at;
  return [...state.projects].sort((a, b) => key(b).localeCompare(key(a)));
}

const sameLocation = (a: Location, b: Location) =>
  a.mode === b.mode && a.page === b.page && a.projectId === b.projectId && a.conversationId === b.conversationId;

function localError(message: string, errorCode: string): { ok: false; error: ProtocolErrorInfo } {
  return { ok: false, error: { code: 0, message, errorCode, retryable: false } };
}

export interface SendInput {
  content: string;
  model: string;
  executionMode: ExecutionMode;
  /** Absolute paths inside the active project (Code mode only). */
  attachments: string[];
}

export function createStore(bridge: CopilopsBridge, timers: Timers = defaultTimers) {
  let state: AppState = {
    runtime: { state: 'starting' },
    status: null,
    projects: [],
    projectsLoaded: false,
    openProjectIds: [],
    activeProjectId: null,
    layout: DEFAULT_LAYOUT,
    lastSeq: 0,
    theme: 'dark',
    copilot: null,
    signingIn: false,
    mode: 'work',
    page: null,
    conversationList: [],
    activeConversationByProject: {},
    activeWorkConversationId: null,
    conversations: {},
    history: { back: [], forward: [] },
    sendError: null,
    approvals: {},
    filesVersion: {},
    terminalRuns: [],
    agents: [],
    tasks: [],
    executions: [],
    maxConcurrent: DEFAULT_MAX_CONCURRENT,
    openFile: null,
  };
  const listeners = new Set<() => void>();
  const pendingWrites = new Map<string, unknown>();
  let restored = false;

  const getState = () => state;
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  };
  const set = (patch: Partial<AppState>) => {
    state = { ...state, ...patch };
    for (const listener of listeners) listener();
  };
  const updateView = (conversationId: string, update: (view: ConversationView) => ConversationView) => {
    const current = state.conversations[conversationId] ?? emptyView();
    set({ conversations: { ...state.conversations, [conversationId]: update(current) } });
  };
  const upsert = (...incoming: Conversation[]) =>
    set({ conversationList: mergeConversations(state.conversationList, incoming) });

  /** Debounced settings write: rapid changes (dragging a splitter) become one write. */
  const persist = (key: string, value: unknown) => {
    const existing = pendingWrites.get(key);
    if (existing !== undefined) timers.clearTimeout(existing);
    pendingWrites.set(
      key,
      timers.setTimeout(() => {
        pendingWrites.delete(key);
        void bridge.request('settings.set', { scope: SETTINGS_SCOPE, key, value });
      }, PERSIST_DELAY_MS),
    );
  };
  const persistTabs = () => persist(TABS_KEY, { open: state.openProjectIds, active: state.activeProjectId });

  async function refreshStatus(): Promise<void> {
    const outcome = await bridge.request('app.get_status', {});
    if (outcome.ok) set({ status: outcome.result });
  }

  async function refreshCopilot(refresh = false): Promise<void> {
    const outcome = await bridge.request('copilot.get_status', { refresh });
    if (outcome.ok) set({ copilot: outcome.result });
  }

  async function loadConversations(projectId?: string): Promise<void> {
    const outcome = await bridge.request(
      'conversation.list',
      projectId ? { project_id: projectId } : { limit: LIST_LIMIT },
    );
    if (outcome.ok) upsert(...outcome.result.conversations);
  }

  async function loadConversation(conversationId: string): Promise<void> {
    const outcome = await bridge.request('conversation.get', { conversation_id: conversationId });
    if (!outcome.ok) return;
    const { conversation, messages, streaming } = outcome.result;
    upsert(conversation);
    updateView(conversationId, () => ({
      messages,
      streaming: streaming
        ? { turnId: streaming.turn_id, content: streaming.content, activity: streaming.activity }
        : null,
      loaded: true,
    }));
  }

  async function loadApprovals(): Promise<void> {
    const outcome = await bridge.request('approval.list', { status: 'pending' });
    if (!outcome.ok) return;
    const pending = Object.fromEntries(outcome.result.approvals.map((a) => [a.id, a]));
    const kept = Object.fromEntries(Object.entries(state.approvals).filter(([, a]) => a.status !== 'pending'));
    set({ approvals: { ...kept, ...pending } });
  }

  async function loadWork(): Promise<void> {
    const [agents, tasks, executions, limit] = await Promise.all([
      bridge.request('agent.list', {}),
      bridge.request('task.list', {}),
      bridge.request('execution.list', { limit: EXECUTION_LIMIT }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: MAX_CONCURRENT_KEY }),
    ]);
    const patch: Partial<AppState> = {};
    if (agents.ok) patch.agents = agents.result.agents;
    if (tasks.ok) patch.tasks = tasks.result.tasks;
    if (executions.ok) patch.executions = executions.result.executions;
    if (limit.ok && typeof limit.result.value === 'number') patch.maxConcurrent = limit.result.value;
    set(patch);
  }

  const setTask = (task: Task) =>
    set({
      tasks: state.tasks.some((t) => t.id === task.id)
        ? state.tasks.map((t) => (t.id === task.id ? task : t))
        : [task, ...state.tasks],
    });

  const setApproval = (approval: Approval) => set({ approvals: { ...state.approvals, [approval.id]: approval } });

  const ensureLoaded = (conversationId: string | null) => {
    if (conversationId && !state.conversations[conversationId]?.loaded) void loadConversation(conversationId);
  };

  /** Loads everything after (re)connecting to the runtime. */
  async function loadAll(): Promise<void> {
    const [projects, layout, tabs, theme, mode, resync] = await Promise.all([
      bridge.request('project.list', {}),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: LAYOUT_KEY }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: TABS_KEY }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: THEME_KEY }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: MODE_KEY }),
      bridge.request('events.resync', { after_seq: state.lastSeq, limit: 1 }),
    ]);
    const patch: Partial<AppState> = {};
    if (projects.ok) {
      const list = projects.result.projects;
      patch.projects = list;
      patch.projectsLoaded = true;
      if (!restored && tabs.ok) {
        const restoredTabs = restoreTabs(tabs.result.value, list);
        patch.openProjectIds = restoredTabs.open;
        patch.activeProjectId = restoredTabs.active;
      } else {
        const known = new Set(list.map((p) => p.id));
        patch.openProjectIds = state.openProjectIds.filter((id) => known.has(id));
        patch.activeProjectId =
          state.activeProjectId && known.has(state.activeProjectId)
            ? state.activeProjectId
            : (patch.openProjectIds[0] ?? null);
      }
    }
    if (layout.ok && layout.result.value !== null && layout.result.value !== undefined) {
      patch.layout = normalizeLayout(layout.result.value);
    }
    if (!restored && theme.ok && (theme.result.value === 'light' || theme.result.value === 'dark')) {
      patch.theme = theme.result.value;
    }
    if (!restored && mode.ok && (mode.result.value === 'work' || mode.result.value === 'code')) {
      patch.mode = mode.result.value;
    }
    if (resync.ok) patch.lastSeq = Math.max(state.lastSeq, resync.result.latest_seq);
    restored = true;
    set(patch);
    void bridge.setTheme(state.theme);
    await Promise.all([
      refreshStatus(),
      refreshCopilot(),
      loadApprovals(),
      loadWork(),
      loadConversations(),
      ...state.openProjectIds.map((id) => loadConversations(id)),
      ...[state.activeWorkConversationId, ...Object.values(state.activeConversationByProject)]
        .filter((id): id is string => Boolean(id))
        .map((id) => loadConversation(id)),
    ]);
  }

  function onRuntimeEvent(event: EventEnvelope): void {
    if (typeof event.seq === 'number' && event.seq > state.lastSeq) set({ lastSeq: event.seq });
    switch (event.event_type) {
      case 'project.created': {
        const project = (event.payload as { project?: Project } | null)?.project;
        if (project && !state.projects.some((p) => p.id === project.id)) set({ projects: [...state.projects, project] });
        void refreshStatus();
        break;
      }
      case 'project.updated': {
        const project = (event.payload as { project?: Project } | null)?.project;
        if (project) set({ projects: state.projects.map((p) => (p.id === project.id ? project : p)) });
        break;
      }
      case 'conversation.created': {
        const conversation = (event.payload as { conversation?: Conversation } | null)?.conversation;
        if (conversation) upsert(conversation);
        break;
      }
      case 'conversation.message_added': {
        const { conversation, message } = event.payload as MessageAddedPayload;
        upsert(conversation);
        updateView(conversation.id, (view) => ({
          ...view,
          messages: view.messages.some((m) => m.id === message.id) ? view.messages : [...view.messages, message],
          streaming: message.role === 'assistant' ? null : view.streaming,
        }));
        break;
      }
      case 'conversation.turn_started': {
        const { conversation_id, turn_id } = event.payload as { conversation_id: string; turn_id: string };
        updateView(conversation_id, (view) => ({
          ...view,
          streaming:
            view.streaming?.turnId === turn_id
              ? view.streaming
              : { turnId: turn_id, content: view.streaming?.content ?? '', activity: view.streaming?.activity ?? [] },
        }));
        break;
      }
      case 'conversation.message_delta': {
        const { conversation_id, turn_id, delta } = event.payload as MessageDeltaPayload;
        updateView(conversation_id, (view) => {
          const same = view.streaming?.turnId === turn_id;
          return {
            ...view,
            streaming: {
              turnId: turn_id,
              content: (same ? (view.streaming?.content ?? '') : '') + delta,
              activity: same ? (view.streaming?.activity ?? []) : [],
            },
          };
        });
        break;
      }
      case 'conversation.tool_activity': {
        const { conversation_id, turn_id, activity } = event.payload as ToolActivityPayload;
        updateView(conversation_id, (view) => {
          const same = view.streaming?.turnId === turn_id;
          return {
            ...view,
            streaming: {
              turnId: turn_id,
              content: same ? (view.streaming?.content ?? '') : '',
              activity: upsertActivity(same ? (view.streaming?.activity ?? []) : [], activity),
            },
          };
        });
        break;
      }
      case 'approval.requested':
      case 'approval.decided': {
        const approval = (event.payload as { approval?: Approval } | null)?.approval;
        if (approval) setApproval(approval);
        break;
      }
      case 'task.updated': {
        const task = (event.payload as { task?: Task } | null)?.task;
        if (task) setTask(task);
        break;
      }
      case 'execution.updated': {
        const execution = (event.payload as { execution?: Execution } | null)?.execution;
        if (!execution) break;
        set({
          executions: state.executions.some((e) => e.id === execution.id)
            ? state.executions.map((e) => (e.id === execution.id ? execution : e))
            : [execution, ...state.executions].slice(0, EXECUTION_LIMIT),
        });
        break;
      }
      case 'project.files_changed': {
        const { project_id } = event.payload as FilesChangedPayload;
        set({ filesVersion: { ...state.filesVersion, [project_id]: (state.filesVersion[project_id] ?? 0) + 1 } });
        break;
      }
      case 'terminal.output': {
        const { run_id, data } = event.payload as TerminalOutputPayload;
        set({
          terminalRuns: state.terminalRuns.map((run) =>
            run.id === run_id ? { ...run, output: (run.output + data).slice(-MAX_TERMINAL_OUTPUT) } : run,
          ),
        });
        break;
      }
      case 'terminal.exited': {
        const { run_id, exit_code, cancelled } = event.payload as TerminalExitedPayload;
        set({
          terminalRuns: state.terminalRuns.map((run) =>
            run.id === run_id ? { ...run, running: false, exitCode: exit_code ?? null, cancelled } : run,
          ),
        });
        const run = state.terminalRuns.find((r) => r.id === run_id);
        if (run) set({ filesVersion: { ...state.filesVersion, [run.projectId]: (state.filesVersion[run.projectId] ?? 0) + 1 } });
        break;
      }
      case 'conversation.turn_finished': {
        const { conversation_id } = event.payload as { conversation_id: string };
        updateView(conversation_id, (view) => ({ ...view, streaming: null }));
        break;
      }
      case 'copilot.status_changed':
        set({ copilot: event.payload as CopilotStatus, signingIn: false });
        break;
      default:
        break;
    }
  }

  function handleMessage(message: ShellMessage): void {
    if (message.kind === 'runtime-state') {
      const wasConnected = state.runtime.state === 'connected';
      set({ runtime: message.info });
      if (message.info.state === 'connected' && !wasConnected) void loadAll();
      return;
    }
    onRuntimeEvent(message.event);
  }

  // --- Navigation ----------------------------------------------------------

  const location = (): Location => ({
    mode: state.mode,
    page: state.page,
    projectId: state.activeProjectId,
    conversationId: currentConversationId(state),
  });

  function apply(target: Location): void {
    const patch: Partial<AppState> = { mode: target.mode, page: target.page };
    const projectId = target.projectId && state.projects.some((p) => p.id === target.projectId) ? target.projectId : null;
    if (projectId) {
      const opening = !state.openProjectIds.includes(projectId);
      patch.openProjectIds = opening ? [...state.openProjectIds, projectId] : state.openProjectIds;
      patch.activeProjectId = projectId;
      if (target.mode === 'code') {
        patch.activeConversationByProject = { ...state.activeConversationByProject, [projectId]: target.conversationId };
      }
      if (opening) void loadConversations(projectId);
    }
    if (target.mode === 'work') patch.activeWorkConversationId = target.conversationId;
    const modeChanged = target.mode !== state.mode;
    const tabsChanged = patch.openProjectIds !== state.openProjectIds || patch.activeProjectId !== undefined;
    set(patch);
    if (modeChanged) persist(MODE_KEY, target.mode);
    if (tabsChanged) persistTabs();
    ensureLoaded(target.conversationId);
  }

  /** Goes to `target`, remembering where we were for Back. */
  function navigate(target: Location): void {
    const here = location();
    if (sameLocation(here, target)) return;
    set({ history: { back: [...state.history.back, here].slice(-HISTORY_LIMIT), forward: [] }, sendError: null });
    apply(target);
  }

  function back(): void {
    const previous = state.history.back.at(-1);
    if (!previous) return;
    set({ history: { back: state.history.back.slice(0, -1), forward: [location(), ...state.history.forward] } });
    apply(previous);
  }

  function forward(): void {
    const next = state.history.forward[0];
    if (!next) return;
    set({ history: { back: [...state.history.back, location()], forward: state.history.forward.slice(1) } });
    apply(next);
  }

  function setMode(mode: Mode): void {
    const projectId = state.activeProjectId;
    navigate({
      mode,
      page: null,
      projectId,
      conversationId:
        mode === 'work'
          ? state.activeWorkConversationId
          : projectId
            ? (state.activeConversationByProject[projectId] ?? null)
            : null,
    });
  }

  function openPage(page: Page): void {
    navigate({ ...location(), page });
  }

  /** The home screen of the current mode: a new conversation. */
  function newConversation(): void {
    navigate({ ...location(), page: null, conversationId: null });
  }

  function openConversation(conversation: Conversation): void {
    navigate({
      mode: conversation.session_type,
      page: null,
      projectId: conversation.project_id ?? state.activeProjectId,
      conversationId: conversation.id,
    });
  }

  /** Opens a project in Code mode (as a tab), on its last conversation. */
  function openProject(projectId: string): void {
    navigate({
      mode: 'code',
      page: null,
      projectId,
      conversationId: state.activeConversationByProject[projectId] ?? null,
    });
  }

  function closeProject(id: string): void {
    const index = state.openProjectIds.indexOf(id);
    if (index === -1) return;
    const open = state.openProjectIds.filter((x) => x !== id);
    const active =
      state.activeProjectId === id ? (open[index] ?? open[index - 1] ?? null) : state.activeProjectId;
    set({ openProjectIds: open, activeProjectId: active });
    persistTabs();
  }

  function cycleProject(direction: 1 | -1): void {
    const open = state.openProjectIds;
    if (open.length < 2 || !state.activeProjectId) return;
    const index = open.indexOf(state.activeProjectId);
    const next = open[(index + direction + open.length) % open.length];
    if (next) openProject(next);
  }

  // --- Preferences ---------------------------------------------------------

  function setLayout(partial: Partial<Layout>): void {
    const layout = normalizeLayout({ ...state.layout, ...partial });
    set({ layout });
    persist(LAYOUT_KEY, layout);
  }

  function setTheme(theme: ThemeName): void {
    set({ theme });
    persist(THEME_KEY, theme);
    void bridge.setTheme(theme);
  }

  // --- Commands ------------------------------------------------------------

  /**
   * Sends a message in the current mode. On the home screen the conversation is
   * created first and opened once the message is sent (or has failed, in which
   * case the text moves to the new conversation's composer with the error).
   */
  async function sendMessage(input: SendInput): Promise<{ ok: true } | { ok: false; error: ProtocolErrorInfo }> {
    const key = composerKey(state);
    set({ sendError: null });
    const fail = (error: ProtocolErrorInfo) => {
      set({ sendError: error.message });
      return { ok: false as const, error };
    };
    const projectId = state.mode === 'code' ? state.activeProjectId : null;
    if (state.mode === 'code' && !projectId) {
      return fail(localError('Choose a project folder first.', 'ui.project_required').error);
    }
    let created: Conversation | null = null;
    let conversationId = currentConversationId(state);
    if (!conversationId) {
      const outcome = await bridge.request('conversation.create', projectId ? { project_id: projectId } : {});
      if (!outcome.ok) return fail(outcome.error);
      created = outcome.result.conversation;
      upsert(created);
      updateView(created.id, () => ({ messages: [], streaming: null, loaded: true }));
      conversationId = created.id;
    }
    const id = conversationId;
    const outcome = await bridge.request(
      'conversation.send_message',
      {
        conversation_id: id,
        content: input.content,
        model: input.model,
        execution_mode: input.executionMode,
        attachments: input.attachments,
      },
      { idempotencyKey: crypto.randomUUID() },
    );
    drafts.delete(key);
    if (!outcome.ok) {
      drafts.set(id, input.content);
      if (created) openConversation(created);
      return fail(outcome.error);
    }
    const { user_message: message, turn_id: turnId } = outcome.result;
    updateView(id, (view) => ({
      ...view,
      loaded: true,
      messages: view.messages.some((m) => m.id === message.id) ? view.messages : [...view.messages, message],
      streaming: view.streaming ?? { turnId, content: '', activity: [] },
    }));
    if (created) openConversation(created);
    return { ok: true };
  }

  async function cancelTurn(conversationId: string): Promise<void> {
    await bridge.request('conversation.cancel', { conversation_id: conversationId });
  }

  async function signIn(): Promise<void> {
    set({ signingIn: true });
    const outcome = await bridge.request('copilot.sign_in', {});
    if (!outcome.ok) set({ signingIn: false });
  }

  async function setPinned(projectId: string, pinned: boolean): Promise<void> {
    const outcome = await bridge.request('project.set_pinned', { project_id: projectId, pinned });
    if (outcome.ok) {
      const project = outcome.result.project;
      set({ projects: state.projects.map((p) => (p.id === project.id ? project : p)) });
    }
  }

  async function createProject(
    request: ProjectCreateRequest,
    idempotencyKey: string,
  ): Promise<RequestOutcome<ProjectCreateResult>> {
    const outcome = await bridge.request('project.create', request, { idempotencyKey });
    if (outcome.ok) {
      const project = outcome.result.project;
      if (!state.projects.some((p) => p.id === project.id)) set({ projects: [...state.projects, project] });
      openProject(project.id);
    }
    return outcome;
  }

  function getProject(id: string): Promise<RequestOutcome<ProjectGetResult>> {
    return bridge.request('project.get', { project_id: id });
  }

  async function decideApproval(approvalId: string, decision: ApprovalDecision): Promise<RequestOutcome<{ approval: Approval }>> {
    const outcome = await bridge.request('approval.decide', { approval_id: approvalId, decision });
    if (outcome.ok) setApproval(outcome.result.approval);
    else void loadApprovals();
    return outcome;
  }

  function gitStatus(projectId: string): Promise<RequestOutcome<GitStatusResult>> {
    return bridge.request('git.status', { project_id: projectId });
  }

  function gitDiff(projectId: string, path: string | null, staged = false): Promise<RequestOutcome<GitDiffResult>> {
    return bridge.request('git.diff', { project_id: projectId, path, staged });
  }

  function listFiles(projectId: string, path: string): Promise<RequestOutcome<FileListResult>> {
    return bridge.request('file.list', { project_id: projectId, path });
  }

  function readFile(projectId: string, path: string): Promise<RequestOutcome<FileReadResult>> {
    return bridge.request('file.read', { project_id: projectId, path });
  }

  function writeFile(
    projectId: string,
    path: string,
    content: string,
    expectedSha256: string | null,
  ): Promise<RequestOutcome<FileWriteResult>> {
    return bridge.request(
      'file.write',
      { project_id: projectId, path, content, expected_sha256: expectedSha256 },
      { idempotencyKey: crypto.randomUUID() },
    );
  }

  async function createTask(request: TaskCreateRequest): Promise<RequestOutcome<{ task: Task }>> {
    const outcome = await bridge.request('task.create', request, { idempotencyKey: crypto.randomUUID() });
    if (outcome.ok) setTask(outcome.result.task);
    return outcome;
  }

  async function startTask(taskId: string): Promise<void> {
    const outcome = await bridge.request('task.start', { task_id: taskId });
    if (outcome.ok) setTask(outcome.result.task);
  }

  async function cancelTask(taskId: string): Promise<void> {
    const outcome = await bridge.request('task.cancel', { task_id: taskId });
    if (outcome.ok) setTask(outcome.result.task);
  }

  function setMaxConcurrent(limit: number): void {
    set({ maxConcurrent: limit });
    persist(MAX_CONCURRENT_KEY, limit);
  }

  /** Opens a conversation that may not be loaded yet (an agent's working conversation). */
  async function openConversationById(conversationId: string): Promise<void> {
    if (!state.conversationList.some((c) => c.id === conversationId)) await loadConversation(conversationId);
    const conversation = state.conversationList.find((c) => c.id === conversationId);
    if (conversation) openConversation(conversation);
  }

  function openFileInEditor(projectId: string, path: string | null): void {
    set({ openFile: path ? { projectId, path } : null });
  }

  async function runCommand(projectId: string, command: string): Promise<RequestOutcome<{ run_id: string }>> {
    const outcome = await bridge.request(
      'terminal.run',
      { project_id: projectId, command },
      { idempotencyKey: crypto.randomUUID() },
    );
    if (outcome.ok) {
      const run: TerminalRun = {
        id: outcome.result.run_id,
        projectId,
        command,
        output: '',
        running: true,
        exitCode: null,
        cancelled: false,
      };
      set({ terminalRuns: [...state.terminalRuns.filter((r) => r.id !== run.id), run].slice(-50) });
    }
    return outcome;
  }

  async function cancelCommand(runId: string): Promise<void> {
    await bridge.request('terminal.cancel', { run_id: runId });
  }

  function clearTerminal(projectId: string): void {
    set({ terminalRuns: state.terminalRuns.filter((r) => r.projectId !== projectId || r.running) });
  }

  async function getInstructions(projectId: string): Promise<string> {
    const outcome = await bridge.request('settings.get', { scope: projectId, key: INSTRUCTIONS_KEY });
    return outcome.ok && typeof outcome.result.value === 'string' ? outcome.result.value : '';
  }

  async function setInstructions(projectId: string, text: string): Promise<boolean> {
    const outcome = await bridge.request('settings.set', { scope: projectId, key: INSTRUCTIONS_KEY, value: text });
    return outcome.ok;
  }

  async function start(): Promise<() => void> {
    const unsubscribe = bridge.onMessage(handleMessage);
    const info = await bridge.getRuntimeState();
    if (info) {
      set({ runtime: info });
      if (info.state === 'connected') await loadAll();
    }
    return unsubscribe;
  }

  return {
    getState,
    subscribe,
    start,
    refreshStatus,
    refreshCopilot,
    signIn,
    navigate,
    back,
    forward,
    setMode,
    openPage,
    newConversation,
    openConversation,
    openProject,
    closeProject,
    cycleProject,
    setLayout,
    setTheme,
    sendMessage,
    cancelTurn,
    setPinned,
    createProject,
    getProject,
    decideApproval,
    createTask,
    startTask,
    cancelTask,
    setMaxConcurrent,
    openConversationById,
    gitStatus,
    gitDiff,
    listFiles,
    readFile,
    writeFile,
    openFileInEditor,
    runCommand,
    cancelCommand,
    clearTerminal,
    getInstructions,
    setInstructions,
    selectDirectory: () => bridge.selectDirectory(),
    selectFiles: (defaultPath?: string) => bridge.selectFiles(defaultPath),
  };
}

export type Store = ReturnType<typeof createStore>;

export const StoreContext = createContext<Store | null>(null);

export function useStore(): Store {
  const store = useContext(StoreContext);
  if (!store) throw new Error('StoreContext is missing');
  return store;
}

export function useAppState(): AppState {
  const store = useStore();
  return useSyncExternalStore(store.subscribe, store.getState);
}
