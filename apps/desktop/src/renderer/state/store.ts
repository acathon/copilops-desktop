// Application state for the renderer. Server state comes only from the runtime
// protocol; UI preferences are persisted through `settings.*` commands.
import type {
  Project,
  ProjectCreateRequest,
  ProjectCreateResult,
  ProjectGetResult,
  RequestOutcome,
  StatusResult,
} from '@copilops/protocol';
import { createContext, useContext, useSyncExternalStore } from 'react';
import type { CopilopsBridge, RuntimeStateInfo, ShellMessage } from '../../shared/bridge';
import { DEFAULT_LAYOUT, type Layout, normalizeLayout, restoreTabs } from './layout';

export interface AppState {
  runtime: RuntimeStateInfo;
  status: StatusResult | null;
  projects: Project[];
  projectsLoaded: boolean;
  openProjectIds: string[];
  activeProjectId: string | null;
  layout: Layout;
  lastSeq: number;
}

export const SETTINGS_SCOPE = 'global';
export const LAYOUT_KEY = 'ui.layout';
export const TABS_KEY = 'ui.open_projects';
export const PERSIST_DELAY_MS = 300;

interface Timers {
  setTimeout: (fn: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
}

const defaultTimers: Timers = {
  setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  clearTimeout: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
};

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
  };
  const listeners = new Set<() => void>();
  const pendingWrites = new Map<string, unknown>();
  let tabsRestored = false;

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

  /** Loads everything after (re)connecting to the runtime. */
  async function loadAll(): Promise<void> {
    const [projects, layout, tabs, resync] = await Promise.all([
      bridge.request('project.list', {}),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: LAYOUT_KEY }),
      bridge.request('settings.get', { scope: SETTINGS_SCOPE, key: TABS_KEY }),
      bridge.request('events.resync', { after_seq: state.lastSeq, limit: 1 }),
    ]);
    const patch: Partial<AppState> = {};
    if (projects.ok) {
      const list = projects.result.projects;
      patch.projects = list;
      patch.projectsLoaded = true;
      if (!tabsRestored && tabs.ok) {
        const restored = restoreTabs(tabs.result.value, list);
        patch.openProjectIds = restored.open;
        patch.activeProjectId = restored.active;
        tabsRestored = true;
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
    if (resync.ok) patch.lastSeq = Math.max(state.lastSeq, resync.result.latest_seq);
    set(patch);
    await refreshStatus();
  }

  function handleMessage(message: ShellMessage): void {
    if (message.kind === 'runtime-state') {
      const wasConnected = state.runtime.state === 'connected';
      set({ runtime: message.info });
      if (message.info.state === 'connected' && !wasConnected) void loadAll();
      return;
    }
    const { event } = message;
    if (typeof event.seq === 'number' && event.seq > state.lastSeq) set({ lastSeq: event.seq });
    if (event.event_type === 'project.created') {
      const project = (event.payload as { project?: Project } | null)?.project;
      if (project && !state.projects.some((p) => p.id === project.id)) {
        set({ projects: [...state.projects, project] });
      }
      void refreshStatus();
    }
  }

  function openProject(id: string): void {
    const open = state.openProjectIds.includes(id) ? state.openProjectIds : [...state.openProjectIds, id];
    set({ openProjectIds: open, activeProjectId: id });
    persistTabs();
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
    openProject,
    selectProject,
    closeProject,
    cycleProject,
    setLayout,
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
