import type { Project } from '@copilops/protocol';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { CopilopsBridge, ShellMessage } from '../../src/shared/bridge';
import { CONTEXT_BOUNDS, normalizeLayout, restoreTabs, SIDEBAR_BOUNDS } from '../../src/renderer/state/layout';
import {
  conversationsOfProject,
  createStore,
  currentConversationId,
  drafts,
  LAYOUT_KEY,
  MODE_KEY,
  PERSIST_DELAY_MS,
  TABS_KEY,
} from '../../src/renderer/state/store';

const project = (id: string, name = id): Project => ({
  id,
  name,
  repository_path: `C:\\src\\${name}`,
  status: 'active',
  pinned: false,
  created_at: '2026-12-14T10:00:00.000Z',
  updated_at: '2026-12-14T10:00:00.000Z',
});

interface Call {
  command: string;
  payload: unknown;
}

function fakeBridge(initial: { projects: Project[]; settings?: Record<string, unknown>; failSend?: boolean }) {
  const calls: Call[] = [];
  let created = 0;
  let listener: ((message: ShellMessage) => void) | undefined;
  let projects = [...initial.projects];
  const settings = new Map(Object.entries(initial.settings ?? {}));
  const bridge = {
    async request(command: string, payload: Record<string, unknown>) {
      calls.push({ command, payload });
      switch (command) {
        case 'project.list':
          return { ok: true, result: { projects } };
        case 'settings.get':
          return { ok: true, result: { value: settings.get(payload.key as string) ?? null } };
        case 'settings.set':
          settings.set(payload.key as string, payload.value);
          return { ok: true, result: { ok: true } };
        case 'events.resync':
          return { ok: true, result: { events: [], latest_seq: 7, has_more: false } };
        case 'copilot.get_status':
          return {
            ok: true,
            result: {
              cli_available: true,
              cli_version: '1.0.0',
              signed_in: true,
              login: 'octo',
              models: [{ id: 'auto', name: 'Auto' }],
              default_model: 'auto',
              message: null,
            },
          };
        case 'conversation.list':
          return { ok: true, result: { conversations: [] } };
        case 'project.set_pinned': {
          projects = projects.map((p) => (p.id === payload.project_id ? { ...p, pinned: payload.pinned as boolean } : p));
          return { ok: true, result: { project: projects.find((p) => p.id === payload.project_id) } };
        }
        case 'conversation.create':
          created += 1;
          return {
            ok: true,
            result: {
              conversation: {
                id: `conv-${created}`,
                project_id: payload.project_id ?? null,
                title: 'New conversation',
                session_type: payload.project_id ? 'code' : 'work',
                model: null,
                created_at: '2026-12-14T10:00:00.000Z',
                updated_at: '2026-12-14T10:00:00.000Z',
              },
            },
          };
        case 'conversation.send_message':
          if (initial.failSend) {
            return { ok: false, error: { code: -32022, message: 'Copilot is unavailable', errorCode: 'x', retryable: false } };
          }
          return {
            ok: true,
            result: {
              turn_id: 'turn-1',
              user_message: {
                id: 'msg-1',
                conversation_id: payload.conversation_id,
                sequence: 1,
                role: 'user',
                content: payload.content,
                status: 'complete',
                error: null,
                model: payload.model,
                attachments: payload.attachments ?? [],
                execution_mode: payload.execution_mode ?? null,
                created_at: '2026-12-14T10:00:01.000Z',
              },
            },
          };
        case 'app.get_status':
          return {
            ok: true,
            result: {
              runtime_version: '0.1.0',
              protocol_version: 1,
              uptime_ms: 1,
              schema_version: 1,
              project_count: projects.length,
              latest_event_seq: 7,
            },
          };
        default:
          return { ok: false, error: { code: -32601, message: 'unknown', errorCode: 'x', retryable: false } };
      }
    },
    selectDirectory: async () => null,
    selectFiles: async () => [],
    setTheme: async () => {},
    getRuntimeState: async () => ({ state: 'connected' as const }),
    onMessage(l: (message: ShellMessage) => void) {
      listener = l;
      return () => {
        listener = undefined;
      };
    },
  };
  return {
    bridge: bridge as unknown as CopilopsBridge,
    calls,
    settings,
    emit: (message: ShellMessage) => listener?.(message),
    setProjects: (next: Project[]) => {
      projects = next;
    },
  };
}

describe('layout helpers', () => {
  test('normalizeLayout clamps and defaults', () => {
    expect(normalizeLayout({ sidebarWidth: 10, contextWidth: 9999, contextCollapsed: false })).toEqual({
      sidebarWidth: SIDEBAR_BOUNDS.min,
      sidebarCollapsed: false,
      contextWidth: CONTEXT_BOUNDS.max,
      contextCollapsed: false,
    });
    const fallback = normalizeLayout('garbage');
    expect(fallback.sidebarWidth).toBe(SIDEBAR_BOUNDS.initial);
    expect(fallback.contextCollapsed).toBe(true);
  });

  test('restoreTabs drops unknown and duplicate ids', () => {
    const projects = [project('a'), project('b')];
    expect(restoreTabs({ open: ['a', 'x', 'a', 'b'], active: 'x' }, projects)).toEqual({ open: ['a', 'b'], active: 'a' });
    expect(restoreTabs(null, projects)).toEqual({ open: [], active: null });
  });
});

describe('store', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  test('start loads projects, layout and persisted tabs', async () => {
    const fake = fakeBridge({
      projects: [project('a', 'Alpha'), project('b', 'Beta')],
      settings: {
        [LAYOUT_KEY]: { sidebarWidth: 300, contextWidth: 280, contextCollapsed: false },
        [TABS_KEY]: { open: ['b', 'gone'], active: 'b' },
      },
    });
    const store = createStore(fake.bridge);
    await store.start();
    const state = store.getState();
    expect(state.projects.map((p) => p.name)).toEqual(['Alpha', 'Beta']);
    expect(state.openProjectIds).toEqual(['b']);
    expect(state.activeProjectId).toBe('b');
    expect(state.layout.sidebarWidth).toBe(300);
    expect(state.lastSeq).toBe(7);
    expect(state.status?.project_count).toBe(2);
  });

  test('closing the active tab selects its right neighbour, then the left one', async () => {
    const fake = fakeBridge({ projects: [project('a'), project('b'), project('c')] });
    const store = createStore(fake.bridge);
    await store.start();
    store.openProject('a');
    store.openProject('b');
    store.openProject('c');
    store.openProject('b');
    store.closeProject('b');
    expect(store.getState().activeProjectId).toBe('c');
    store.closeProject('c');
    expect(store.getState().activeProjectId).toBe('a');
    store.cycleProject(1);
    expect(store.getState().activeProjectId).toBe('a');
  });

  test('layout changes are clamped and persisted once after a burst', async () => {
    const fake = fakeBridge({ projects: [] });
    const store = createStore(fake.bridge);
    await store.start();
    for (let width = 250; width < 400; width += 10) store.setLayout({ sidebarWidth: width });
    store.setLayout({ contextWidth: 5 });
    expect(store.getState().layout.contextWidth).toBe(CONTEXT_BOUNDS.min);
    expect(fake.calls.filter((c) => c.command === 'settings.set')).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(PERSIST_DELAY_MS + 10);
    const writes = fake.calls.filter((c) => c.command === 'settings.set');
    expect(writes).toHaveLength(1);
    expect(fake.settings.get(LAYOUT_KEY)).toMatchObject({ sidebarWidth: SIDEBAR_BOUNDS.max, contextWidth: CONTEXT_BOUNDS.min });
  });

  test('sending creates the conversation, streams deltas and settles on the stored reply', async () => {
    const fake = fakeBridge({ projects: [project('p', 'Proj')] });
    const store = createStore(fake.bridge);
    await store.start();
    expect(store.getState().copilot?.signed_in).toBe(true);
    store.openProject('p');

    const sent = await store.sendMessage({ content: 'Hello', model: 'auto', executionMode: 'plan', attachments: [] });
    expect(sent.ok).toBe(true);
    expect(store.getState().activeConversationByProject.p).toBe('conv-1');
    expect(conversationsOfProject(store.getState(), 'p').map((c) => c.id)).toEqual(['conv-1']);
    expect(fake.calls.find((c) => c.command === 'conversation.send_message')?.payload).toMatchObject({
      conversation_id: 'conv-1',
      execution_mode: 'plan',
      attachments: [],
    });
    expect(store.getState().conversations['conv-1']?.messages.map((m) => m.content)).toEqual(['Hello']);

    const envelope = (event_type: string, payload: unknown, seq: number | null = null) => ({
      protocol_version: 1,
      event_id: `${event_type}-${seq}`,
      seq,
      event_type,
      occurred_at: '2026-12-14T10:00:02.000Z',
      project_id: 'p',
      payload,
    });
    fake.emit({ kind: 'runtime-event', event: envelope('conversation.message_delta', { conversation_id: 'conv-1', turn_id: 'turn-1', delta: 'Hi ' }) });
    fake.emit({ kind: 'runtime-event', event: envelope('conversation.message_delta', { conversation_id: 'conv-1', turn_id: 'turn-1', delta: 'there' }) });
    expect(store.getState().conversations['conv-1']?.streaming?.content).toBe('Hi there');

    const reply = {
      id: 'msg-2',
      conversation_id: 'conv-1',
      sequence: 2,
      role: 'assistant',
      content: 'Hi there',
      status: 'complete',
      error: null,
      model: 'auto',
      created_at: '2026-12-14T10:00:03.000Z',
    };
    const conversation = { ...conversationsOfProject(store.getState(), 'p')[0], title: 'Hello', updated_at: '2026-12-14T10:00:03.000Z' };
    fake.emit({ kind: 'runtime-event', event: envelope('conversation.message_added', { conversation, message: reply }, 12) });
    const view = store.getState().conversations['conv-1'];
    expect(view?.streaming).toBeNull();
    expect(view?.messages.map((m) => m.id)).toEqual(['msg-1', 'msg-2']);
    expect(conversationsOfProject(store.getState(), 'p')[0]?.title).toBe('Hello');
    expect(store.getState().lastSeq).toBe(12);
  });

  test('work mode conversations have no project; code mode needs one', async () => {
    const fake = fakeBridge({ projects: [project('p', 'Proj')], settings: { [MODE_KEY]: 'work' } });
    const store = createStore(fake.bridge);
    await store.start();
    expect(store.getState().mode).toBe('work');

    const sent = await store.sendMessage({ content: 'Plan my week', model: 'auto', executionMode: 'ask', attachments: [] });
    expect(sent.ok).toBe(true);
    expect(fake.calls.find((c) => c.command === 'conversation.create')?.payload).toEqual({});
    expect(store.getState().activeWorkConversationId).toBe('conv-1');
    expect(store.getState().conversationList[0]?.session_type).toBe('work');

    store.setMode('code');
    expect(currentConversationId(store.getState())).toBeNull();
    const refused = await store.sendMessage({ content: 'x', model: 'auto', executionMode: 'ask', attachments: [] });
    expect(refused.ok).toBe(false);
    expect(store.getState().sendError).toBe('Choose a project folder first.');
    await vi.advanceTimersByTimeAsync(PERSIST_DELAY_MS + 10);
    expect(fake.settings.get(MODE_KEY)).toBe('code');
  });

  test('back and forward walk the navigation history', async () => {
    const fake = fakeBridge({ projects: [project('p', 'Proj')] });
    const store = createStore(fake.bridge);
    await store.start();
    store.openPage('library');
    store.openProject('p');
    store.openPage('agents');
    expect(store.getState().page).toBe('agents');
    store.back();
    expect(store.getState()).toMatchObject({ page: null, mode: 'code', activeProjectId: 'p' });
    store.back();
    expect(store.getState()).toMatchObject({ page: 'library', mode: 'work' });
    store.forward();
    expect(store.getState()).toMatchObject({ page: null, mode: 'code' });
    store.openPage('skills');
    expect(store.getState().history.forward).toEqual([]);
  });

  test('a failed first message keeps its text and opens the new conversation with the error', async () => {
    const fake = fakeBridge({ projects: [], failSend: true });
    const store = createStore(fake.bridge);
    await store.start();
    const result = await store.sendMessage({ content: 'Hello?', model: 'auto', executionMode: 'ask', attachments: [] });
    expect(result.ok).toBe(false);
    expect(store.getState().activeWorkConversationId).toBe('conv-1');
    expect(store.getState().sendError).toBe('Copilot is unavailable');
    expect(drafts.get('conv-1')).toBe('Hello?');
  });

  test('pinning updates the project', async () => {
    const fake = fakeBridge({ projects: [project('p', 'Proj')] });
    const store = createStore(fake.bridge);
    await store.start();
    await store.setPinned('p', true);
    expect(store.getState().projects[0]?.pinned).toBe(true);
  });

  test('project.created events add the project once and reconnects reload the list', async () => {
    const fake = fakeBridge({ projects: [project('a')] });
    const store = createStore(fake.bridge);
    await store.start();
    const event = {
      protocol_version: 1,
      event_id: 'e1',
      seq: 9,
      event_type: 'project.created',
      occurred_at: '2026-12-14T10:00:00.000Z',
      project_id: 'n',
      payload: { project: project('n', 'New') },
    };
    fake.emit({ kind: 'runtime-event', event });
    fake.emit({ kind: 'runtime-event', event });
    expect(store.getState().projects.map((p) => p.id)).toEqual(['a', 'n']);
    expect(store.getState().lastSeq).toBe(9);

    fake.setProjects([project('a'), project('n'), project('z')]);
    fake.emit({ kind: 'runtime-state', info: { state: 'reconnecting' } });
    fake.emit({ kind: 'runtime-state', info: { state: 'connected' } });
    await vi.waitFor(() => expect(store.getState().projects).toHaveLength(3));
    expect(store.getState().runtime.state).toBe('connected');
  });
});
