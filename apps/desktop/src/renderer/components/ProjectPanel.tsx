// Code-mode side panel for the active project: Files (lazy tree), Changes (Git
// status and diffs), Terminal (the user's own commands, run by the runtime) and
// Project (instructions for the agent, details).
import type { FileEntry, GitFileChange, GitStatusResult, Project } from '@copilops/protocol';
import { type FormEvent, type KeyboardEvent, useEffect, useId, useRef, useState } from 'react';
import { useAppState, useStore } from '../state/store';
import { DiffView } from './DiffView';
import { ChevronRightIcon, FileIcon, FolderIcon, RefreshIcon } from './icons';
import styles from './ProjectPanel.module.css';

type Tab = 'files' | 'changes' | 'terminal' | 'project';
const TABS: { key: Tab; label: string }[] = [
  { key: 'files', label: 'Files' },
  { key: 'changes', label: 'Changes' },
  { key: 'terminal', label: 'Terminal' },
  { key: 'project', label: 'Project' },
];

// ---------------------------------------------------------------- Files

function TreeLevel({
  project,
  path,
  depth,
  expanded,
  onToggle,
}: {
  project: Project;
  path: string;
  depth: number;
  expanded: Set<string>;
  onToggle: (path: string) => void;
}) {
  const store = useStore();
  const { filesVersion, openFile } = useAppState();
  const version = filesVersion[project.id] ?? 0;
  const [entries, setEntries] = useState<FileEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: reload when files change.
  useEffect(() => {
    let live = true;
    void store.listFiles(project.id, path).then((outcome) => {
      if (!live) return;
      if (outcome.ok) {
        setEntries(outcome.result.entries);
        setError(null);
      } else setError(outcome.error.message);
    });
    return () => {
      live = false;
    };
  }, [store, project.id, path, version]);

  if (error) return <p className={styles.muted}>{error}</p>;
  if (!entries) return depth === 0 ? <p className={styles.muted}>Loading…</p> : null;
  if (entries.length === 0 && depth === 0) return <p className={styles.muted}>This folder is empty.</p>;
  return (
    <ul className={styles.tree} role={depth === 0 ? 'tree' : 'group'} aria-label={depth === 0 ? 'Project files' : undefined}>
      {entries.map((entry) => {
        const isDir = entry.kind === 'directory';
        const open = isDir && expanded.has(entry.path);
        const selected = !isDir && openFile?.projectId === project.id && openFile.path === entry.path;
        return (
          <li key={entry.path} role="treeitem" aria-expanded={isDir ? open : undefined} aria-selected={selected}>
            <button
              type="button"
              className={styles.node}
              style={{ paddingInlineStart: `${8 + depth * 14}px` }}
              onClick={() => (isDir ? onToggle(entry.path) : store.openFileInEditor(project.id, entry.path))}
              data-selected={selected}
              data-testid="file-node"
            >
              {isDir ? (
                <span className={styles.twisty} data-open={open}>
                  <ChevronRightIcon size={12} />
                </span>
              ) : (
                <span className={styles.twisty} />
              )}
              {isDir ? <FolderIcon size={14} /> : <FileIcon size={14} />}
              <span className={styles.nodeLabel}>{entry.name}</span>
            </button>
            {open ? (
              <TreeLevel project={project} path={entry.path} depth={depth + 1} expanded={expanded} onToggle={onToggle} />
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}

function FilesTab({ project }: { project: Project }) {
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const toggle = (path: string) =>
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  return (
    <div className={styles.scroll}>
      <TreeLevel project={project} path="" depth={0} expanded={expanded} onToggle={toggle} />
    </div>
  );
}

// ---------------------------------------------------------------- Changes

const STATUS_LETTER: Record<GitFileChange['status'], string> = {
  modified: 'M',
  added: 'A',
  deleted: 'D',
  renamed: 'R',
  copied: 'C',
  type_changed: 'T',
  untracked: 'U',
  conflicted: '!',
};

function ChangesTab({ project }: { project: Project }) {
  const store = useStore();
  const { filesVersion } = useAppState();
  const version = filesVersion[project.id] ?? 0;
  const [status, setStatus] = useState<GitStatusResult | null>(null);
  const [selected, setSelected] = useState<GitFileChange | null>(null);
  const [diff, setDiff] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: refresh on file changes and on demand.
  useEffect(() => {
    let live = true;
    void store.gitStatus(project.id).then((outcome) => {
      if (live && outcome.ok) setStatus(outcome.result);
    });
    return () => {
      live = false;
    };
  }, [store, project.id, version, tick]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: reload the diff when files change.
  useEffect(() => {
    if (!selected) {
      setDiff(null);
      return;
    }
    let live = true;
    void store.gitDiff(project.id, selected.path, selected.staged).then((outcome) => {
      if (!live) return;
      setDiff(outcome.ok ? outcome.result.diff || 'No differences.' : outcome.error.message);
    });
    return () => {
      live = false;
    };
  }, [store, project.id, selected, version]);

  if (!status) return <p className={styles.muted}>Loading…</p>;
  if (!status.is_repository) {
    return <p className={styles.muted}>{status.message ?? 'This folder is not a Git repository.'}</p>;
  }
  const staged = status.changes.filter((c) => c.staged);
  const unstaged = status.changes.filter((c) => !c.staged);
  const group = (title: string, list: GitFileChange[]) =>
    list.length > 0 ? (
      <section className={styles.group}>
        <h3 className={styles.groupTitle}>
          {title} <span className={styles.count}>{list.length}</span>
        </h3>
        <ul className={styles.changes}>
          {list.map((change) => {
            const isSelected = selected?.path === change.path && selected.staged === change.staged;
            return (
              <li key={`${change.staged}-${change.path}`}>
                <button
                  type="button"
                  className={styles.change}
                  aria-pressed={isSelected}
                  onClick={() => setSelected(isSelected ? null : change)}
                  title={change.path}
                  data-testid="git-change"
                >
                  <span className={styles.changePath}>{change.path}</span>
                  <span className={styles.letter} data-status={change.status} title={change.status}>
                    {STATUS_LETTER[change.status]}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </section>
    ) : null;

  return (
    <div className={styles.scroll}>
      <div className={styles.branch}>
        <span>
          <strong>{status.branch ?? 'Detached HEAD'}</strong>
          {status.upstream ? ` · ${status.ahead}↑ ${status.behind}↓` : ''}
        </span>
        <button type="button" className={styles.iconButton} aria-label="Refresh changes" onClick={() => setTick((t) => t + 1)}>
          <RefreshIcon size={15} />
        </button>
      </div>
      {status.changes.length === 0 ? <p className={styles.muted}>No changes. The working tree is clean.</p> : null}
      {group('Staged', staged)}
      {group('Changes', unstaged)}
      {selected && diff !== null ? (
        <section className={styles.diff} aria-label={`Diff of ${selected.path}`}>
          <div className={styles.diffHeader}>
            <span className={styles.changePath}>{selected.path}</span>
            {selected.status !== 'deleted' ? (
              <button type="button" className="btn btn-ghost" onClick={() => store.openFileInEditor(project.id, selected.path)}>
                Open file
              </button>
            ) : null}
          </div>
          <DiffView diff={diff} />
        </section>
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------- Terminal

// biome-ignore lint/suspicious/noControlCharactersInRegex: strips terminal escape sequences.
const ANSI = /\u001b\[[0-9;?]*[ -/]*[@-~]/g;

function TerminalTab({ project }: { project: Project }) {
  const store = useStore();
  const { terminalRuns } = useAppState();
  const runs = terminalRuns.filter((r) => r.projectId === project.id);
  const [command, setCommand] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<string[]>([]);
  const [cursor, setCursor] = useState(-1);
  const output = useRef<HTMLDivElement>(null);
  const inputId = useId();
  const lastOutput = runs.at(-1)?.output;

  // biome-ignore lint/correctness/useExhaustiveDependencies: follow new output.
  useEffect(() => {
    const el = output.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [runs.length, lastOutput]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const text = command.trim();
    if (!text) return;
    setError(null);
    const outcome = await store.runCommand(project.id, text);
    if (outcome.ok) {
      setHistory((h) => [...h.filter((c) => c !== text), text].slice(-50));
      setCursor(-1);
      setCommand('');
    } else setError(outcome.error.message);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowUp' && history.length > 0) {
      event.preventDefault();
      const next = cursor < 0 ? history.length - 1 : Math.max(0, cursor - 1);
      setCursor(next);
      setCommand(history[next] ?? '');
    } else if (event.key === 'ArrowDown' && cursor >= 0) {
      event.preventDefault();
      const next = cursor + 1;
      setCursor(next >= history.length ? -1 : next);
      setCommand(next >= history.length ? '' : (history[next] ?? ''));
    }
  };

  return (
    <div className={styles.terminal}>
      <div ref={output} className={styles.terminalOutput} role="log" aria-label="Terminal output" data-testid="terminal-output">
        {runs.length === 0 ? (
          <p className={styles.muted}>
            Commands run in {project.name} with PowerShell, as in your own terminal. Agents cannot use this terminal.
          </p>
        ) : null}
        {runs.map((run) => (
          <section key={run.id} className={styles.run}>
            <div className={styles.runHeader}>
              <code className={styles.runCommand}>&gt; {run.command}</code>
              {run.running ? (
                <button type="button" className="btn btn-ghost" onClick={() => void store.cancelCommand(run.id)}>
                  Stop
                </button>
              ) : (
                <span className={styles.exit} data-ok={run.exitCode === 0}>
                  {run.cancelled ? 'Stopped' : `Exit ${run.exitCode ?? '?'}`}
                </span>
              )}
            </div>
            {run.output ? <pre className={styles.runOutput}>{run.output.replace(ANSI, '')}</pre> : null}
          </section>
        ))}
      </div>
      {error ? (
        <p className={styles.error} role="alert">
          {error}
        </p>
      ) : null}
      <form className={styles.prompt} onSubmit={submit}>
        <label htmlFor={inputId} className="visually-hidden">
          Command
        </label>
        <span className={styles.promptSign} aria-hidden="true">
          PS&gt;
        </span>
        <input
          id={inputId}
          className={styles.promptInput}
          value={command}
          placeholder="Run a command in the project folder"
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => setCommand(e.target.value)}
          onKeyDown={onKeyDown}
          data-testid="terminal-input"
        />
        {runs.some((r) => !r.running) ? (
          <button type="button" className="btn btn-ghost" onClick={() => store.clearTerminal(project.id)}>
            Clear
          </button>
        ) : null}
      </form>
    </div>
  );
}

// ---------------------------------------------------------------- Project

function ProjectTab({ project }: { project: Project }) {
  const store = useStore();
  const [files, setFiles] = useState<string[]>([]);
  const [text, setText] = useState('');
  const [saved, setSaved] = useState('');
  const [state, setState] = useState<'idle' | 'saving' | 'saved' | 'error'>('idle');
  const id = useId();

  useEffect(() => {
    let live = true;
    void store.getProject(project.id).then((outcome) => {
      if (live && outcome.ok) setFiles(outcome.result.instruction_files);
    });
    void store.getInstructions(project.id).then((value) => {
      if (!live) return;
      setText(value);
      setSaved(value);
    });
    return () => {
      live = false;
    };
  }, [store, project.id]);

  const save = async () => {
    setState('saving');
    const ok = await store.setInstructions(project.id, text);
    setState(ok ? 'saved' : 'error');
    if (ok) setSaved(text);
  };

  return (
    <div className={styles.scroll}>
      <section className={styles.section}>
        <h3 className={styles.groupTitle}>Folder</h3>
        <p className={styles.mono}>{project.repository_path}</p>
      </section>
      <section className={styles.section}>
        <label htmlFor={id} className={styles.groupTitle}>
          Instructions for the agent
        </label>
        <p className={styles.muted}>Added to every new Code conversation in this project.</p>
        <textarea
          id={id}
          className={styles.instructions}
          value={text}
          rows={6}
          maxLength={8000}
          placeholder="For example: use pnpm, write tests with Vitest, keep functions small."
          onChange={(e) => {
            setText(e.target.value);
            setState('idle');
          }}
          data-testid="project-instructions"
        />
        <div className={styles.row}>
          <button type="button" className="btn" onClick={() => void save()} disabled={text === saved || state === 'saving'}>
            {state === 'saving' ? 'Saving…' : 'Save instructions'}
          </button>
          <span className={styles.muted} role="status">
            {state === 'saved' ? 'Saved' : state === 'error' ? 'Could not save' : ''}
          </span>
        </div>
      </section>
      <section className={styles.section}>
        <h3 className={styles.groupTitle}>Repository instructions</h3>
        {files.length > 0 ? (
          <ul className={styles.fileList}>
            {files.map((file) => (
              <li key={file}>
                <button type="button" className={styles.linkButton} onClick={() => store.openFileInEditor(project.id, file)}>
                  {file}
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className={styles.muted}>No AGENTS.md or .github/copilot-instructions.md in this project.</p>
        )}
      </section>
    </div>
  );
}

export function ProjectPanel({ project, hidden }: { project: Project; hidden: boolean }) {
  const [tab, setTab] = useState<Tab>('files');
  const tabsId = useId();
  return (
    <aside id="context-panel" className={styles.panel} hidden={hidden} aria-label="Project" data-testid="project-panel">
      <div className={styles.tabs} role="tablist" aria-label="Project panel">
        {TABS.map((t) => (
          <button
            key={t.key}
            type="button"
            role="tab"
            id={`${tabsId}-${t.key}`}
            aria-selected={tab === t.key}
            aria-controls={`${tabsId}-panel`}
            tabIndex={tab === t.key ? 0 : -1}
            className={styles.tab}
            onClick={() => setTab(t.key)}
            onKeyDown={(event) => {
              const index = TABS.findIndex((x) => x.key === tab);
              if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
                event.preventDefault();
                const next = TABS[(index + (event.key === 'ArrowRight' ? 1 : TABS.length - 1)) % TABS.length];
                if (next) {
                  setTab(next.key);
                  document.getElementById(`${tabsId}-${next.key}`)?.focus();
                }
              }
            }}
            data-testid={`panel-tab-${t.key}`}
          >
            {t.label}
          </button>
        ))}
      </div>
      <div id={`${tabsId}-panel`} role="tabpanel" aria-labelledby={`${tabsId}-${tab}`} className={styles.body}>
        {tab === 'files' ? <FilesTab project={project} /> : null}
        {tab === 'changes' ? <ChangesTab project={project} /> : null}
        {tab === 'terminal' ? <TerminalTab project={project} /> : null}
        {tab === 'project' ? <ProjectTab project={project} /> : null}
      </div>
    </aside>
  );
}
