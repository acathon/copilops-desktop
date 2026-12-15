// Agent dashboard: what is running now (as a tree of who delegated to whom),
// recent runs, and the agents with what the runtime allows them to do.
import type { Execution } from '@copilops/protocol';
import { useEffect, useState } from 'react';
import { activeTurns, pendingApprovals, useAppState, useStore } from '../state/store';
import styles from './AgentsPage.module.css';
import { AgentsIcon, GitHubIcon, TasksIcon } from './icons';
import { copilotState, PageFrame, scopeOf, timeAgo } from './PageFrame';
import pages from './Pages.module.css';

type Status = Execution['status'];
const ACTIVE = new Set<Status>(['created', 'queued', 'starting', 'running', 'waiting_for_approval', 'paused', 'validating']);
const EDIT_TOOLS = ['project_edit_file', 'project_create_file'];

const LABEL: Record<Status, string> = {
  created: 'Starting',
  queued: 'Queued',
  starting: 'Starting',
  running: 'Working',
  waiting_for_approval: 'Waiting for you',
  paused: 'Paused',
  validating: 'Checking',
  succeeded: 'Finished',
  failed: 'Failed',
  cancelled: 'Stopped',
  timed_out: 'Timed out',
};

function tone(status: Status): 'good' | 'warn' | 'idle' | 'live' {
  if (status === 'succeeded') return 'good';
  if (status === 'cancelled') return 'idle';
  if (status === 'running' || status === 'starting' || status === 'validating') return 'live';
  return 'warn';
}

function duration(execution: Execution, now: number): string {
  if (!execution.started_at) return '';
  const end = execution.finished_at ? Date.parse(execution.finished_at) : now;
  const seconds = Math.max(0, Math.round((end - Date.parse(execution.started_at)) / 1000));
  return seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
}

function ExecutionRow({ execution, depth, now }: { execution: Execution; depth: number; now: number }) {
  const store = useStore();
  const { projects } = useAppState();
  const active = ACTIVE.has(execution.status);
  const conversationId = execution.conversation_id;
  const details = [
    execution.title,
    projects.find((p) => p.id === execution.project_id)?.name,
    execution.tool_calls > 0 ? `${execution.tool_calls} tool ${execution.tool_calls === 1 ? 'call' : 'calls'}` : null,
    duration(execution, now),
    execution.finished_at ? timeAgo(execution.finished_at, now) : null,
    execution.error,
  ].filter(Boolean);
  return (
    <li
      className={pages.row}
      style={{ paddingInlineStart: `${depth * 26}px` }}
      data-testid="execution-row"
      data-status={execution.status}
    >
      <button
        type="button"
        className={pages.rowMain}
        onClick={() => (conversationId ? void store.openConversationById(conversationId) : undefined)}
      >
        {depth > 0 ? (
          <span className={styles.branch} aria-hidden="true">
            └
          </span>
        ) : null}
        <AgentsIcon size={17} />
        <span className={pages.rowText}>
          <span className={pages.rowTitle}>{execution.agent_name}</span>
          <span className={pages.rowMeta}>{details.join(' · ')}</span>
        </span>
        <span className={pages.pill} data-tone={tone(execution.status)}>
          {LABEL[execution.status]}
        </span>
      </button>
      {active && conversationId ? (
        <button type="button" className="btn" onClick={() => void store.cancelTurn(conversationId)}>
          Stop
        </button>
      ) : null}
    </li>
  );
}

/** Parents first, each followed by the runs it delegated. */
function tree(executions: Execution[]): { execution: Execution; depth: number }[] {
  const ids = new Set(executions.map((e) => e.id));
  const children = (id: string) => executions.filter((e) => e.parent_execution_id === id).reverse();
  return executions
    .filter((e) => !e.parent_execution_id || !ids.has(e.parent_execution_id))
    .flatMap((e) => [{ execution: e, depth: 0 }, ...children(e.id).map((c) => ({ execution: c, depth: 1 }))]);
}

export function AgentsPage() {
  const store = useStore();
  const state = useAppState();
  const [now, setNow] = useState(() => Date.now());
  const status = copilotState(state.copilot, state.signingIn);
  const active = state.executions.filter((e) => ACTIVE.has(e.status));
  // The finished runs of a working agent stay in its tree.
  const activeIds = new Set(active.map((e) => e.id));
  const live = state.executions.filter(
    (e) => activeIds.has(e.id) || (e.parent_execution_id && activeIds.has(e.parent_execution_id)),
  );
  const recent = state.executions.filter((e) => !live.includes(e)).slice(0, 40);
  const work = activeTurns(state).filter(({ conversation }) => conversation.session_type === 'work');
  const waiting = pendingApprovals(state).length;
  const running = active.length + work.length;

  useEffect(() => {
    if (running === 0) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running]);

  return (
    <PageFrame testId="page-agents" title="Agents" description="Who is working, on what, and what each agent is allowed to do.">
      <div className={pages.summary} data-testid="agents-summary">
        <span>
          {running === 0 ? 'No agent is working right now.' : `${running} working`}
          {waiting > 0 ? ` · ${waiting} waiting for your review` : ''}
        </span>
        <button type="button" className="btn" onClick={() => store.openPage('tasks')}>
          <TasksIcon size={16} />
          View tasks
        </button>
      </div>
      {running > 0 ? (
        <>
          <h2 className={pages.sectionTitle}>Working now</h2>
          <ul className={pages.list} data-testid="executions-live">
            {tree(live).map(({ execution, depth }) => (
              <ExecutionRow key={execution.id} execution={execution} depth={depth} now={now} />
            ))}
            {work.map(({ conversation, content }) => (
              <li key={conversation.id} className={pages.row}>
                <button type="button" className={pages.rowMain} onClick={() => store.openConversation(conversation)}>
                  <AgentsIcon size={17} />
                  <span className={pages.rowText}>
                    <span className={pages.rowTitle}>GitHub Copilot</span>
                    <span className={pages.rowMeta}>
                      {conversation.title} · {scopeOf(conversation, state)}
                    </span>
                  </span>
                  <span className={pages.pill} data-tone="live">
                    {content ? 'Responding' : 'Thinking'}
                  </span>
                </button>
                <button type="button" className="btn" onClick={() => void store.cancelTurn(conversation.id)}>
                  Stop
                </button>
              </li>
            ))}
          </ul>
        </>
      ) : null}
      {recent.length > 0 ? (
        <>
          <h2 className={pages.sectionTitle}>Recent runs</h2>
          <ul className={pages.list} data-testid="executions-recent">
            {tree(recent).map(({ execution, depth }) => (
              <ExecutionRow key={execution.id} execution={execution} depth={depth} now={now} />
            ))}
          </ul>
        </>
      ) : null}
      <h2 className={pages.sectionTitle}>Available agents</h2>
      <ul className={pages.list}>
        {state.agents.map((agent) => (
          <li key={agent.id} className={styles.agent} data-testid={`agent-${agent.id}`}>
            <details>
              <summary>
                {agent.id === 'copilot-chat' ? <GitHubIcon size={17} /> : <AgentsIcon size={17} />}
                <span className={pages.rowText}>
                  <span className={pages.rowTitle}>{agent.name}</span>
                  <span className={pages.rowMeta}>{agent.description}</span>
                </span>
                {agent.id === 'copilot-chat' ? (
                  <span className={pages.pill} data-tone={status.tone}>
                    {status.label}
                  </span>
                ) : null}
                <span className={styles.access}>
                  {agent.tools.some((t) => EDIT_TOOLS.includes(t)) ? 'Edits with your approval' : 'Read-only'}
                </span>
              </summary>
              <div className={styles.details}>
                <p>{agent.instructions}</p>
                <p className={pages.muted}>Tools the runtime allows</p>
                <ul className={pages.chips}>
                  {agent.tools.map((tool) => (
                    <li key={tool} className={pages.chip}>
                      {tool.replace(/^project_/, '').replaceAll('_', ' ')}
                    </li>
                  ))}
                </ul>
              </div>
            </details>
          </li>
        ))}
      </ul>
    </PageFrame>
  );
}
