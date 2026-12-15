// Navigation destinations: Projects, Library, Agents (dashboard), Tasks,
// Integrations and Skills. Every page shows real runtime state; none is a mock.
import type { Conversation, CopilotStatus } from '@copilops/protocol';
import { type ReactNode, useState } from 'react';
import {
  type AppState,
  activeTurns,
  conversationsOfProject,
  type Page,
  pendingApprovals,
  useAppState,
  useStore,
} from '../state/store';
import { approvalActivity, ReviewCard } from './ActivityList';
import {
  ChatIcon,
  CodeIcon,
  FolderIcon,
  FolderPlusIcon,
  GitHubIcon,
  PinIcon,
  RefreshIcon,
  SearchIcon,
  SkillsIcon,
  TasksIcon,
} from './icons';
import styles from './Pages.module.css';

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });

export function timeAgo(iso: string, now = Date.now()): string {
  const seconds = Math.round((new Date(iso).getTime() - now) / 1000);
  const abs = Math.abs(seconds);
  if (abs < 60) return relative.format(0, 'second');
  if (abs < 3600) return relative.format(Math.round(seconds / 60), 'minute');
  if (abs < 86_400) return relative.format(Math.round(seconds / 3600), 'hour');
  return relative.format(Math.round(seconds / 86_400), 'day');
}

function scopeOf(conversation: Conversation, state: AppState): string {
  if (conversation.session_type === 'work') return 'Work';
  return state.projects.find((p) => p.id === conversation.project_id)?.name ?? 'Code';
}

function copilotState(copilot: CopilotStatus | null, signingIn: boolean): { label: string; tone: 'good' | 'warn' | 'idle' } {
  if (!copilot) return { label: 'Checking', tone: 'idle' };
  if (!copilot.cli_available) return { label: 'CLI not found', tone: 'warn' };
  if (signingIn) return { label: 'Signing in', tone: 'idle' };
  return copilot.signed_in ? { label: 'Connected', tone: 'good' } : { label: 'Not signed in', tone: 'warn' };
}

function PageFrame(props: { title: string; description: string; actions?: ReactNode; children: ReactNode; testId: string }) {
  return (
    <div className={styles.page} data-testid={props.testId}>
      <div className={styles.inner}>
        <header className={styles.header}>
          <div>
            <h1 className={styles.title}>{props.title}</h1>
            <p className={styles.description}>{props.description}</p>
          </div>
          {props.actions ? <div className={styles.actions}>{props.actions}</div> : null}
        </header>
        {props.children}
      </div>
    </div>
  );
}

function Empty({ icon, title, body, action }: { icon: ReactNode; title: string; body: string; action?: ReactNode }) {
  return (
    <div className={styles.empty}>
      <span className={styles.emptyIcon}>{icon}</span>
      <p className={styles.emptyTitle}>{title}</p>
      <p className={styles.emptyBody}>{body}</p>
      {action}
    </div>
  );
}

function ProjectsPage({ onAddProject }: { onAddProject: () => void }) {
  const store = useStore();
  const state = useAppState();
  const projects = [...state.projects].sort(
    (a, b) => Number(b.pinned) - Number(a.pinned) || a.name.localeCompare(b.name),
  );
  const add = (
    <button type="button" className="btn btn-primary" onClick={onAddProject} data-testid="projects-add">
      <FolderPlusIcon size={16} />
      Add project
    </button>
  );
  return (
    <PageFrame
      testId="page-projects"
      title="Projects"
      description="Folders CopilOps works in. Each project keeps its own conversations, context and approvals."
      actions={add}
    >
      {projects.length > 0 ? (
        <ul className={styles.list}>
          {projects.map((project) => {
            const count = conversationsOfProject(state, project.id).length;
            return (
              <li key={project.id} className={styles.row}>
                <button type="button" className={styles.rowMain} onClick={() => store.openProject(project.id)}>
                  <FolderIcon size={18} />
                  <span className={styles.rowText}>
                    <span className={styles.rowTitle}>{project.name}</span>
                    <span className={styles.rowMeta}>{project.repository_path}</span>
                  </span>
                  <span className={styles.rowAside}>
                    {count} {count === 1 ? 'conversation' : 'conversations'}
                  </span>
                </button>
                <button
                  type="button"
                  className={styles.rowAction}
                  aria-label={project.pinned ? `Unpin ${project.name}` : `Pin ${project.name}`}
                  aria-pressed={project.pinned}
                  onClick={() => void store.setPinned(project.id, !project.pinned)}
                >
                  <PinIcon size={15} />
                </button>
              </li>
            );
          })}
        </ul>
      ) : (
        <Empty
          icon={<FolderIcon size={22} />}
          title="No projects yet"
          body="Add a folder to start Code conversations about it. CopilOps does not change any files when you add one."
        />
      )}
    </PageFrame>
  );
}

type LibraryFilter = 'all' | 'work' | 'code';
const FILTERS: { key: LibraryFilter; label: string }[] = [
  { key: 'all', label: 'All' },
  { key: 'work', label: 'Work' },
  { key: 'code', label: 'Code' },
];

function LibraryPage() {
  const store = useStore();
  const state = useAppState();
  const [filter, setFilter] = useState<LibraryFilter>('all');
  const [query, setQuery] = useState('');
  const needle = query.trim().toLowerCase();
  const list = state.conversationList.filter(
    (c) => (filter === 'all' || c.session_type === filter) && (!needle || c.title.toLowerCase().includes(needle)),
  );
  return (
    <PageFrame testId="page-library" title="Library" description="Every conversation, in Work and in your projects.">
      <div className={styles.toolbar}>
        {/* biome-ignore lint/a11y/useSemanticElements: a labelled group of toggle buttons. */}
        <div className={styles.segmented} role="group" aria-label="Show">
          {FILTERS.map((f) => (
            <button key={f.key} type="button" aria-pressed={filter === f.key} onClick={() => setFilter(f.key)}>
              {f.label}
            </button>
          ))}
        </div>
        <label className={styles.filter}>
          <SearchIcon size={15} />
          <span className="visually-hidden">Filter conversations</span>
          <input type="search" placeholder="Filter by title" value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
      </div>
      {list.length > 0 ? (
        <ul className={styles.list}>
          {list.map((c) => (
            <li key={c.id} className={styles.row}>
              <button type="button" className={styles.rowMain} onClick={() => store.openConversation(c)}>
                {c.session_type === 'work' ? <ChatIcon size={17} /> : <CodeIcon size={17} />}
                <span className={styles.rowText}>
                  <span className={styles.rowTitle}>{c.title}</span>
                  <span className={styles.rowMeta}>{scopeOf(c, state)}</span>
                </span>
                <span className={styles.rowAside}>{timeAgo(c.updated_at)}</span>
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className={styles.muted}>{needle || filter !== 'all' ? 'No conversation matches.' : 'No conversations yet.'}</p>
      )}
    </PageFrame>
  );
}

function AgentsPage() {
  const store = useStore();
  const state = useAppState();
  const status = copilotState(state.copilot, state.signingIn);
  const running = activeTurns(state).length;
  const models = state.copilot?.models.length ?? 0;
  return (
    <PageFrame testId="page-agents" title="Agents" description="The agents CopilOps can delegate to, and what they are doing.">
      <h2 className={styles.sectionTitle}>Available</h2>
      <ul className={styles.list}>
        <li className={styles.row} data-testid="agent-copilot">
          <div className={styles.rowMain}>
            <span className={styles.agentIcon}>
              <GitHubIcon size={18} />
            </span>
            <span className={styles.rowText}>
              <span className={styles.rowTitle}>GitHub Copilot</span>
              <span className={styles.rowMeta}>
                Conversation agent · {models} {models === 1 ? 'model' : 'models'} · tools stay off until the runtime
                authorizes them
              </span>
            </span>
            <span className={styles.pill} data-tone={status.tone}>
              {status.label}
            </span>
          </div>
        </li>
      </ul>
      <h2 className={styles.sectionTitle}>Activity</h2>
      <div className={styles.summary}>
        <span>
          {running === 0 ? 'No agent is working right now.' : `${running} ${running === 1 ? 'conversation' : 'conversations'} in progress.`}
        </span>
        <button type="button" className="btn" onClick={() => store.openPage('tasks')}>
          <TasksIcon size={16} />
          View tasks
        </button>
      </div>
    </PageFrame>
  );
}

function TasksPage() {
  const store = useStore();
  const state = useAppState();
  const turns = activeTurns(state);
  const waiting = pendingApprovals(state);
  return (
    <PageFrame testId="page-tasks" title="Tasks" description="Work agents are doing for you, across Work and your projects.">
      {waiting.length > 0 ? (
        <>
          <h2 className={styles.sectionTitle}>Waiting for your review</h2>
          <div className={styles.reviews}>
            {waiting.map((approval) => (
              <ReviewCard key={approval.id} activity={approvalActivity(approval)} />
            ))}
          </div>
        </>
      ) : null}
      <h2 className={styles.sectionTitle}>In progress</h2>
      {turns.length > 0 ? (
        <ul className={styles.list}>
          {turns.map(({ conversation, content }) => (
            <li key={conversation.id} className={styles.row}>
              <button type="button" className={styles.rowMain} onClick={() => store.openConversation(conversation)}>
                <span className={styles.live} aria-hidden="true" />
                <span className={styles.rowText}>
                  <span className={styles.rowTitle}>{conversation.title}</span>
                  <span className={styles.rowMeta}>
                    {scopeOf(conversation, state)} · {content ? 'Responding' : 'Thinking'}
                  </span>
                </span>
              </button>
              <button type="button" className="btn" onClick={() => void store.cancelTurn(conversation.id)}>
                Stop
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <Empty
          icon={<TasksIcon size={22} />}
          title="Nothing in progress"
          body="When an agent is answering or working on something, it appears here with a way to stop it."
        />
      )}
    </PageFrame>
  );
}

function IntegrationsPage() {
  const store = useStore();
  const state = useAppState();
  const { copilot, signingIn } = state;
  const status = copilotState(copilot, signingIn);
  const detail = !copilot
    ? 'Checking…'
    : copilot.signed_in
      ? `Signed in as ${copilot.login ?? 'your GitHub account'}${copilot.cli_version ? ` · CLI ${copilot.cli_version}` : ''}`
      : (copilot.message ?? (copilot.cli_available ? 'Not signed in' : 'Copilot CLI not found'));
  const connected = state.runtime.state === 'connected';
  let action: ReactNode = null;
  if (copilot && !copilot.cli_available) {
    action = (
      <button type="button" className="btn" onClick={() => void store.refreshCopilot(true)} disabled={!connected}>
        <RefreshIcon size={15} />
        Check again
      </button>
    );
  } else if (copilot && !copilot.signed_in) {
    action = (
      <button
        type="button"
        className="btn btn-primary"
        onClick={() => void store.signIn()}
        disabled={!connected || signingIn}
        data-testid="integration-connect"
      >
        <GitHubIcon size={15} />
        {signingIn ? 'Waiting for browser…' : 'Connect'}
      </button>
    );
  } else if (copilot) {
    action = (
      <button type="button" className="btn" onClick={() => void store.refreshCopilot(true)} disabled={!connected}>
        <RefreshIcon size={15} />
        Refresh
      </button>
    );
  }
  return (
    <PageFrame
      testId="page-integrations"
      title="Integrations"
      description="Services CopilOps connects to. Each keeps its own sign-in: CopilOps never asks for or stores tokens."
    >
      <h2 className={styles.sectionTitle}>Connected services</h2>
      <ul className={styles.list}>
        <li className={styles.row} data-testid="integration-copilot">
          <div className={styles.rowMain}>
            <span className={styles.agentIcon}>
              <GitHubIcon size={18} />
            </span>
            <span className={styles.rowText}>
              <span className={styles.rowTitle}>GitHub Copilot</span>
              <span className={styles.rowMeta}>{detail}</span>
            </span>
            <span className={styles.pill} data-tone={status.tone}>
              {status.label}
            </span>
          </div>
          {action}
        </li>
      </ul>
      {copilot && copilot.models.length > 0 ? (
        <>
          <h2 className={styles.sectionTitle}>Models available to you</h2>
          <ul className={styles.chips}>
            {copilot.models.map((m) => (
              <li key={m.id} className={styles.chip}>
                {m.name}
              </li>
            ))}
          </ul>
        </>
      ) : null}
      <h2 className={styles.sectionTitle}>MCP servers</h2>
      <p className={styles.muted}>
        None connected. Personal MCP servers are not loaded: each server will be authorized by the CopilOps runtime
        before an agent can use it.
      </p>
    </PageFrame>
  );
}

function SkillsPage() {
  return (
    <PageFrame testId="page-skills" title="Skills" description="Reusable instructions and tools that agents can apply to your work.">
      <Empty
        icon={<SkillsIcon size={22} />}
        title="No skills installed"
        body="Skills run under the same runtime policy and approvals as every other tool. None are installed in this workspace yet."
      />
    </PageFrame>
  );
}

export function PageView({ page, onAddProject }: { page: Page; onAddProject: () => void }) {
  switch (page) {
    case 'projects':
      return <ProjectsPage onAddProject={onAddProject} />;
    case 'library':
      return <LibraryPage />;
    case 'agents':
      return <AgentsPage />;
    case 'tasks':
      return <TasksPage />;
    case 'integrations':
      return <IntegrationsPage />;
    case 'skills':
      return <SkillsPage />;
  }
}
