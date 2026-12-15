// Application state for the renderer. Server state comes only from the runtime
// protocol; UI preferences are persisted through `settings.*` commands.
import type {
  Conversation,
  CopilotStatus,
  EventEnvelope,
  Message,
  MessageAddedPayload,
  MessageDeltaPayload,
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

export interface ConversationView {
  messages: Message[];
  /** Text streamed so far for the turn in progress, if any. */
  streaming: { turnId: string; content: string } | null;
  loaded: boolean;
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
  conversationsByProject: Record<string, Conversation[]>;
  activeConversationByProject: Record<string, string | null>;
  conversations: Record<string, ConversationView>;
}

export const SETTINGS_SCOPE = 'global';
export const LAYOUT_KEY = 'ui.layout';
export const TABS_KEY = 'ui.open_projects';
export const THEME_KEY = 'ui.theme';
export const PERSIST_DELAY_MS = 300;

interface Timers {
  setTimeout: (fn: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
}

const defaultTimers: Timers = {
  setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  clearTimeout: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
};

const emptyView = (): ConversationView => ({ messages: [], streaming: null, loaded: false });

function upsertConversation(list: Conversation[], conversation: Conversation): Conversation[] {
  const rest = list.filter((c) => c.id !== conversation.id);
  return [conversation, ...rest].sort((a, b) => b.updated_at.localeCompare(a.updated_at));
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
    conversationsByProject: {},
    activeConversationByProject: {},
    conversations: {},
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

  async function loadConversations(projectId: string): Promise<void> {
    const outcome = await bridge.request('conversation.list', { project_id: projectId });
    if (!outcome.ok) return;
    set({ conversationsByProject: { ...state.conversationsByProject, [projectId]: outcome.result.conversations } });
  }

  async function loadConversation(conversationId: string): Promise<void> {
    const outcome = await bridge.request('conversation.get', { conversation_id: conversationId });
    if (!outcome.ok) return;
    const { messages, streaming } = outcome.result;
    updateView(conversationId, () => ({
      messages,
      streaming: streaming ? { turnId: streaming.turn_id, content: streaming.content } : null,
      loaded: true,
    }));
  }

  /** Loads everything after (re)connecting to the runtime. */
  async function loadAll(): Promise<void> {
    const [projects, layout, tabs, theme, resync] = await Promise.all([
      bridge.request('project.list', {}),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: LAYOUT_KEY }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: TABS_KEY }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: THEME_KEY }),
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
    if (resync.ok) patch.lastSeq = Math.max(state.lastSeq, resync.result.latest_seq);
    restored = true;
    set(patch);
    void bridge.setTheme(state.theme);
    await Promise.all([
      refreshStatus(),
      refreshCopilot(),
      ...state.openProjectIds.map((id) => loadConversations(id)),
      ...Object.values(state.activeConversationByProject)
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
      case 'conversation.created': {
        const conversation = (event.payload as { conversation?: Conversation } | null)?.conversation;
        const projectId = conversation?.project_id;
        if (conversation && projectId) {
          const list = state.conversationsByProject[projectId] ?? [];
          set({ conversationsByProject: { ...state.conversationsByProject, [projectId]: upsertConversation(list, conversation) } });
        }
        break;
      }
      case 'conversation.message_added': {
        const { conversation, message } = event.payload as MessageAddedPayload;
        const projectId = conversation.project_id;
        if (projectId) {
          const list = state.conversationsByProject[projectId] ?? [];
          set({ conversationsByProject: { ...state.conversationsByProject, [projectId]: upsertConversation(list, conversation) } });
        }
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
          streaming: view.streaming?.turnId === turn_id ? view.streaming : { turnId: turn_id, content: view.streaming?.content ?? '' },
        }));
        break;
      }
      case 'conversation.message_delta': {
        const { conversation_id, turn_id, delta } = event.payload as MessageDeltaPayload;
        updateView(conversation_id, (view) => ({
          ...view,
          streaming: { turnId: turn_id, content: (view.streaming?.turnId === turn_id ? view.streaming.content : '') + delta },
        }));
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

  function openProject(id: string): void {
    const open = state.openProjectIds.includes(id) ? state.openProjectIds : [...state.openProjectIds, id];
    set({ openProjectIds: open, activeProjectId: id });
    persistTabs();
    if (!state.conversationsByProject[id]) void loadConversations(id);
  }

  function selectProject(id: string): void {
    if (!state.openProjectIds.includes(id) || state.activeProjectId === id) return;
    set({ activeProjectId: id });
    persistTabs();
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
    if (next) selectProject(next);
  }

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

  function selectConversation(projectId: string, conversationId: string | null): void {
    set({ activeConversationByProject: { ...state.activeConversationByProject, [projectId]: conversationId } });
    if (conversationId && !state.conversations[conversationId]?.loaded) void loadConversation(conversationId);
  }

  /** Sends a message, creating the conversation first when none is selected. */
  async function sendMessage(
    projectId: string,
    content: string,
    model: string,
  ): Promise<{ ok: true } | { ok: false; error: ProtocolErrorInfo }> {
    let conversationId = state.activeConversationByProject[projectId] ?? null;
    if (!conversationId) {
      const created = await bridge.request('conversation.create', { project_id: projectId });
      if (!created.ok) return created;
      const conversation = created.result.conversation;
      const list = state.conversationsByProject[projectId] ?? [];
      set({ conversationsByProject: { ...state.conversationsByProject, [projectId]: upsertConversation(list, conversation) } });
      updateView(conversation.id, () => ({ messages: [], streaming: null, loaded: true }));
      selectConversation(projectId, conversation.id);
      conversationId = conversation.id;
    }
    const id = conversationId;
    const outcome = await bridge.request(
      'conversation.send_message',
      { conversation_id: id, content, model },
      { idempotencyKey: crypto.randomUUID() },
    );
    if (!outcome.ok) return outcome;
    const { user_message: message, turn_id: turnId } = outcome.result;
    updateView(id, (view) => ({
      ...view,
      loaded: true,
      messages: view.messages.some((m) => m.id === message.id) ? view.messages : [...view.messages, message],
      streaming: view.streaming ?? { turnId, content: '' },
    }));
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
    openProject,
    selectProject,
    closeProject,
    cycleProject,
    setLayout,
    setTheme,
    selectConversation,
    sendMessage,
    cancelTurn,
    createProject,
    getProject,
    selectDirectory: () => bridge.selectDirectory(),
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
