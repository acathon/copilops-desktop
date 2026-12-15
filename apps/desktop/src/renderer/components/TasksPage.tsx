// Tasks: reviews that wait for the user, then a board of delegated work.
// Statuses come from the runtime's scheduler; the board only displays them.
import type { Task, TaskStatus } from '@copilops/protocol';
import { useEffect, useId, useRef, useState } from 'react';
import { type AppState, pendingApprovals, useAppState, useStore } from '../state/store';
import { approvalActivity, ReviewCard } from './ActivityList';
import { AgentsIcon, CloseIcon, PlusIcon, TasksIcon } from './icons';
import { Markdown } from './Markdown';
import { NewTaskDialog } from './NewTaskDialog';
import { Empty, PageFrame } from './PageFrame';
import pages from './Pages.module.css';
import styles from './TasksPage.module.css';

const COLUMNS: { key: string; label: string; statuses: TaskStatus[] }[] = [
  { key: 'todo', label: 'To do', statuses: ['backlog'] },
  { key: 'queued', label: 'Queued', statuses: ['ready'] },
  { key: 'working', label: 'Working', statuses: ['in_progress', 'testing'] },
  { key: 'finished', label: 'Finished', statuses: ['done', 'failed', 'cancelled'] },
];

const STATUS_LABEL: Record<TaskStatus, string> = {
  backlog: 'To do',
  ready: 'Queued',
  in_progress: 'Working',
  review: 'In review',
  testing: 'Testing',
  approval: 'Needs approval',
  done: 'Done',
  failed: 'Failed',
  cancelled: 'Cancelled',
};

/** The tasks this one depends on, in the order they were planned (ids are time-ordered). */
function prerequisitesOf(task: Task, state: AppState): Task[] {
  return state.tasks.filter((t) => task.depends_on.includes(t.id)).sort((a, b) => a.id.localeCompare(b.id));
}

function TaskActions({ task }: { task: Task }) {
  const store = useStore();
  const waiting = task.status === 'backlog' && task.auto_start;
  const startable = task.status === 'failed' || task.status === 'cancelled' || (task.status === 'backlog' && !waiting);
  const stoppable = task.status === 'ready' || task.status === 'in_progress' || waiting;
  return (
    <>
      {startable ? (
        <button type="button" className="btn" onClick={() => void store.startTask(task.id)}>
          {task.status === 'backlog' ? 'Start' : 'Try again'}
        </button>
      ) : null}
      {stoppable ? (
        <button type="button" className="btn" onClick={() => void store.cancelTask(task.id)}>
          {task.status === 'in_progress' ? 'Stop' : 'Cancel'}
        </button>
      ) : null}
    </>
  );
}

function TaskCard({ task, onOpen }: { task: Task; onOpen: () => void }) {
  const state = useAppState();
  const waitingFor = task.status === 'backlog' ? prerequisitesOf(task, state).filter((t) => t.status !== 'done') : [];
  const project = state.projects.find((p) => p.id === task.project_id);
  const reviewing = pendingApprovals(state).some((a) => a.conversation_id && a.conversation_id === task.conversation_id);
  const ended = task.status === 'failed' || task.status === 'cancelled' || task.status === 'done';
  return (
    <li className={styles.card} data-status={task.status} data-testid="task-card">
      <button type="button" className={styles.cardMain} onClick={onOpen}>
        <span className={styles.cardTitle}>{task.title}</span>
        <span className={styles.cardMeta}>
          {task.agent_name}
          {project ? ` · ${project.name}` : ''}
        </span>
        {task.status === 'in_progress' ? (
          <span className={styles.state} data-tone={reviewing ? 'warn' : 'live'}>
            {reviewing ? 'Waiting for your review' : 'Working'}
          </span>
        ) : null}
        {waitingFor.length > 0 ? (
          <span className={styles.state}>After {waitingFor.map((t) => t.title).join(', ')}</span>
        ) : null}
        {ended ? (
          <span className={styles.state} data-tone={task.status === 'done' ? 'good' : 'warn'}>
            {STATUS_LABEL[task.status]}
            {task.status === 'failed' && task.error ? `: ${task.error}` : ''}
          </span>
        ) : null}
      </button>
      <div className={styles.cardActions}>
        <TaskActions task={task} />
      </div>
    </li>
  );
}

function TaskDialog({ task, onClose }: { task: Task; onClose: () => void }) {
  const store = useStore();
  const state = useAppState();
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useEffect(() => dialog.current?.showModal(), []);
  const prerequisites = prerequisitesOf(task, state);
  const dependents = state.tasks.filter((t) => t.depends_on.includes(task.id));
  const { parent_conversation_id: parentId, conversation_id: workId } = task;
  const open = (conversationId: string) => {
    dialog.current?.close();
    void store.openConversationById(conversationId);
  };
  const list = (title: string, items: string[]) =>
    items.length > 0 ? (
      <section>
        <h3>{title}</h3>
        <ul>
          {items.map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>
      </section>
    ) : null;
  return (
    <dialog ref={dialog} className={styles.dialog} aria-labelledby={titleId} onClose={onClose} data-testid="task-dialog">
      <header className={styles.dialogHeader}>
        <div>
          <h2 id={titleId}>{task.title}</h2>
          <p className={styles.cardMeta}>
            {STATUS_LABEL[task.status]} · {task.agent_name}
            {task.attempts > 1 ? ` · attempt ${task.attempts}` : ''}
          </p>
        </div>
        <button type="button" className={styles.close} aria-label="Close" onClick={() => dialog.current?.close()}>
          <CloseIcon size={15} />
        </button>
      </header>
      <div className={styles.dialogBody}>
        {task.error ? <p className={styles.error}>{task.error}</p> : null}
        {task.description ? (
          <section>
            <h3>Assignment</h3>
            <p className={styles.description}>{task.description}</p>
          </section>
        ) : null}
        {list('Acceptance criteria', task.acceptance_criteria)}
        {list(
          'Starts after',
          prerequisites.map((t) => `${t.title} (${STATUS_LABEL[t.status]})`),
        )}
        {list(
          'Needed by',
          dependents.map((t) => t.title),
        )}
        {task.result ? (
          <section>
            <h3>Report</h3>
            <Markdown text={task.result} />
          </section>
        ) : null}
      </div>
      <footer className={styles.dialogActions}>
        {parentId ? (
          <button type="button" className="btn" onClick={() => open(parentId)}>
            Open the conversation that delegated it
          </button>
        ) : null}
        {workId ? (
          <button type="button" className="btn" onClick={() => open(workId)} data-testid="open-agent-conversation">
            Open the agent’s work
          </button>
        ) : null}
        <TaskActions task={task} />
      </footer>
    </dialog>
  );
}

export function TasksPage() {
  const store = useStore();
  const state = useAppState();
  const [projectFilter, setProjectFilter] = useState('');
  const [openId, setOpenId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const waiting = pendingApprovals(state);
  const tasks = state.tasks.filter((t) => !projectFilter || t.project_id === projectFilter);
  const opened = state.tasks.find((t) => t.id === openId);
  const newTask = (
    <button
      type="button"
      className="btn btn-primary"
      onClick={() => setCreating(true)}
      disabled={state.projects.length === 0}
      title={state.projects.length === 0 ? 'Add a project first' : undefined}
      data-testid="new-task"
    >
      <PlusIcon size={15} />
      New task
    </button>
  );
  return (
    <PageFrame
      wide
      testId="page-tasks"
      title="Tasks"
      description="Work given to agents. Each agent works in its own conversation, with only the tools its role allows."
      actions={newTask}
    >
      {waiting.length > 0 ? (
        <>
          <h2 className={pages.sectionTitle}>Waiting for your review</h2>
          <div className={pages.reviews}>
            {waiting.map((approval) => (
              <ReviewCard key={approval.id} activity={approvalActivity(approval)} />
            ))}
          </div>
        </>
      ) : null}
      {state.tasks.length === 0 ? (
        <Empty
          icon={<TasksIcon size={22} />}
          title="No tasks yet"
          body="Create one here, or ask in a Code conversation for something with several parts: the agent proposes a plan and you approve it."
        />
      ) : (
        <>
          <div className={styles.toolbar}>
            {state.projects.length > 1 ? (
              <label>
                Project
                <select value={projectFilter} onChange={(e) => setProjectFilter(e.target.value)}>
                  <option value="">All</option>
                  {state.projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
              </label>
            ) : null}
            <label>
              Agents at the same time
              <select value={state.maxConcurrent} onChange={(e) => store.setMaxConcurrent(Number(e.target.value))}>
                {[1, 2, 3, 4, 5, 6, 7, 8].map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className={styles.board} data-testid="task-board">
            {COLUMNS.map((column) => {
              const list = tasks.filter((t) => column.statuses.includes(t.status));
              return (
                <section key={column.key} className={styles.column} aria-label={column.label} data-testid={`column-${column.key}`}>
                  <h2 className={styles.columnTitle}>
                    {column.label} <span>{list.length}</span>
                  </h2>
                  {list.length > 0 ? (
                    <ul className={styles.cards}>
                      {list.map((task) => (
                        <TaskCard key={task.id} task={task} onOpen={() => setOpenId(task.id)} />
                      ))}
                    </ul>
                  ) : null}
                </section>
              );
            })}
          </div>
        </>
      )}
      {opened ? <TaskDialog key={opened.id} task={opened} onClose={() => setOpenId(null)} /> : null}
      {creating ? <NewTaskDialog onClose={() => setCreating(false)} /> : null}
    </PageFrame>
  );
}

/** Shown above an agent's working conversation. */
export function TaskBanner({ taskId }: { taskId: string }) {
  const store = useStore();
  const { tasks } = useAppState();
  const task = tasks.find((t) => t.id === taskId);
  return (
    <div className={styles.banner} data-testid="task-banner">
      <AgentsIcon size={16} />
      <span>
        {task ? (
          <>
            <strong>{task.agent_name}</strong> · {task.title} · {STATUS_LABEL[task.status]}
          </>
        ) : (
          'An agent’s working conversation'
        )}
      </span>
      <button type="button" className="btn btn-ghost" onClick={() => store.openPage('tasks')}>
        Back to tasks
      </button>
    </div>
  );
}
