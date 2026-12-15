// The conversation surface of the current mode: the home screen (greeting,
// composer, suggestions) or an open conversation (transcript, docked composer).
import type { ExecutionMode, Project } from '@copilops/protocol';
import type { ReactNode } from 'react';
import { type AppState, composerKey, currentConversationId, useAppState, useStore } from '../state/store';
import { Composer } from './Composer';
import {
  ChevronDownIcon,
  FileIcon,
  FolderIcon,
  FolderPlusIcon,
  GitHubIcon,
  LogoMark,
  PaperclipIcon,
  PlanIcon,
  SearchIcon,
  SparkIcon,
  WarningIcon,
} from './icons';
import { Menu, type MenuItem } from './Menu';
import { TaskBanner } from './TasksPage';
import { Transcript } from './Transcript';
import { type ComposerState, useComposer } from './useComposer';
import styles from './ChatSurface.module.css';

export function greeting(name: string | null, now = new Date()): string {
  const hour = now.getHours();
  const part =
    hour >= 5 && hour < 12
      ? 'Good morning'
      : hour >= 12 && hour < 18
        ? 'Good afternoon'
        : hour >= 18 && hour < 23
          ? 'Good evening'
          : 'Working late';
  return name ? `${part}, ${name}` : part;
}

const canChat = (state: AppState) => state.runtime.state === 'connected' && Boolean(state.copilot?.signed_in);

/** Integrated GitHub Copilot connection strip (shown above the composer when needed). */
export function CopilotNotice() {
  const store = useStore();
  const { copilot, runtime, signingIn } = useAppState();
  if (runtime.state !== 'connected' || !copilot || (copilot.cli_available && copilot.signed_in)) return null;
  if (!copilot.cli_available) {
    return (
      <div className={styles.notice} role="status" data-testid="copilot-notice">
        <WarningIcon />
        <span className={styles.noticeText}>GitHub Copilot CLI was not found. Install it, then check again.</span>
        <button type="button" className={styles.noticeAction} onClick={() => void store.refreshCopilot(true)}>
          Check again
        </button>
      </div>
    );
  }
  return (
    <div className={styles.notice} role="status" data-testid="copilot-notice">
      <GitHubIcon size={16} />
      <span className={styles.noticeText}>
        {signingIn ? 'Finish signing in in the browser window that opened.' : 'Connect GitHub Copilot to start working.'}
      </span>
      {signingIn ? null : (
        <button type="button" className={styles.noticeAction} onClick={() => void store.signIn()} data-testid="connect-copilot">
          Connect
        </button>
      )}
    </div>
  );
}

/** "+" menu: attach project files (Code mode) and add a project folder. */
function useAddItems(project: Project | null, composer: ComposerState, onAddProject: () => void) {
  const store = useStore();
  const attach = async () => {
    if (!project) return;
    composer.addAttachments(await store.selectFiles(project.repository_path));
    composer.focus();
  };
  const items: MenuItem[] = [
    {
      key: 'attach',
      label: 'Attach project files…',
      description: project ? `From ${project.name}` : 'Open a project in Code to attach its files',
      icon: <PaperclipIcon size={16} />,
      disabled: !project,
      onSelect: () => void attach(),
      testId: 'attach-files',
    },
    {
      key: 'add-project',
      label: 'Add project folder…',
      icon: <FolderPlusIcon size={16} />,
      onSelect: onAddProject,
      testId: 'add-project-folder',
    },
  ];
  return { items, attach };
}

function ProjectPicker({ project, onAddProject }: { project: Project | null; onAddProject: () => void }) {
  const store = useStore();
  const { projects } = useAppState();
  return (
    <Menu
      label="Project"
      triggerClassName={styles.picker}
      testId="project-picker"
      trigger={
        <>
          <FolderIcon size={15} />
          <span className={styles.pickerLabel}>{project?.name ?? 'Project or folder'}</span>
          <ChevronDownIcon size={13} />
        </>
      }
      sections={[
        ...(projects.length > 0
          ? [
              {
                label: 'Open in Code',
                items: projects.map((p) => ({
                  key: p.id,
                  label: p.name,
                  description: p.repository_path,
                  checked: p.id === project?.id,
                  onSelect: () => store.openProject(p.id),
                })),
              },
            ]
          : []),
        {
          items: [{ key: 'add', label: 'Add project folder…', icon: <FolderPlusIcon size={16} />, onSelect: onAddProject }],
        },
      ]}
    />
  );
}

interface Suggestion {
  label: string;
  text: string;
  icon: ReactNode;
  mode?: ExecutionMode;
  attach?: boolean;
}

const WORK_SUGGESTIONS: Suggestion[] = [
  {
    label: 'Plan a project milestone',
    text: 'Plan the next milestone for my team: goals, risks and the first three steps.',
    icon: <PlanIcon />,
    mode: 'plan',
  },
  { label: 'Draft documentation', text: 'Draft a clear README section that explains ', icon: <FileIcon size={16} /> },
  { label: 'Explain a technical concept', text: 'Explain in plain words how ', icon: <SparkIcon /> },
];

const CODE_SUGGESTIONS: Suggestion[] = [
  {
    label: 'Review a file for bugs',
    text: 'Review the attached file for bugs and risky code.',
    icon: <SearchIcon size={16} />,
    attach: true,
  },
  { label: 'Explain a file', text: 'Explain what the attached file does, step by step.', icon: <FileIcon size={16} />, attach: true },
  { label: 'Plan a change', text: 'Plan how to implement this change: ', icon: <PlanIcon />, mode: 'plan' },
];

function Home({ project, onAddProject }: { project: Project | null; onAddProject: () => void }) {
  const state = useAppState();
  const composer = useComposer(composerKey(state), null);
  const { items, attach } = useAddItems(project, composer, onAddProject);
  const login = state.copilot?.signed_in ? (state.copilot.login ?? null) : null;
  const needsProject = state.mode === 'code' && !project;
  const suggestions = state.mode === 'work' ? WORK_SUGGESTIONS : project ? CODE_SUGGESTIONS : [];

  const applySuggestion = (s: Suggestion) => {
    composer.setValue(s.text);
    if (s.mode) composer.setExecutionMode(s.mode);
    if (s.attach) void attach();
    requestAnimationFrame(() => {
      const input = composer.inputRef.current;
      input?.focus();
      input?.setSelectionRange(s.text.length, s.text.length);
    });
  };

  return (
    <div className={styles.home} data-testid="home">
      <div className={styles.hero}>
        <h1 className={styles.greeting} data-testid="greeting">
          <LogoMark size={32} />
          <span>{greeting(login)}</span>
        </h1>
        <CopilotNotice />
        <Composer
          variant="hero"
          composer={composer}
          busy={false}
          onStop={() => undefined}
          canSend={canChat(state) && !needsProject}
          placeholder={
            state.mode === 'work'
              ? 'How can I help you today?'
              : project
                ? `Ask about ${project.name}, or attach files to review…`
                : 'Choose a project folder to start'
          }
          models={state.copilot?.models ?? []}
          projectRoot={project?.repository_path ?? null}
          addItems={items}
          footerStart={<ProjectPicker project={project} onAddProject={onAddProject} />}
          error={state.sendError}
          autoFocus
        />
        {suggestions.length > 0 ? (
          <ul className={styles.suggestions} aria-label="Suggestions">
            {suggestions.map((s) => (
              <li key={s.label}>
                <button type="button" className={styles.suggestion} onClick={() => applySuggestion(s)}>
                  {s.icon}
                  {s.label}
                </button>
              </li>
            ))}
          </ul>
        ) : needsProject ? (
          <p className={styles.hint}>
            Code conversations are tied to a project.{' '}
            <button type="button" className={styles.link} onClick={onAddProject}>
              Add a project folder
            </button>{' '}
            or pick one above.
          </p>
        ) : null}
      </div>
    </div>
  );
}

function ConversationView({
  conversationId,
  project,
  onAddProject,
}: {
  conversationId: string;
  project: Project | null;
  onAddProject: () => void;
}) {
  const store = useStore();
  const state = useAppState();
  const view = state.conversations[conversationId];
  const conversation = state.conversationList.find((c) => c.id === conversationId) ?? null;
  const composer = useComposer(conversationId, conversation?.model ?? null);
  const attachProject = conversation?.session_type === 'code' ? project : null;
  const { items } = useAddItems(attachProject, composer, onAddProject);
  const lastUser = view?.messages.findLast((m) => m.role === 'user');

  return (
    <div className={styles.conversation} data-testid="conversation">
      {conversation?.task_id ? <TaskBanner taskId={conversation.task_id} /> : null}
      {view?.loaded ? (
        <Transcript
          messages={view.messages}
          streaming={view.streaming}
          planning={lastUser?.execution_mode === 'plan'}
          projectRoot={project?.repository_path ?? null}
        />
      ) : (
        <p className={styles.loading} role="status">
          Loading conversation…
        </p>
      )}
      <div className={styles.dock}>
        <CopilotNotice />
        <Composer
          variant="docked"
          composer={composer}
          busy={Boolean(view?.streaming)}
          onStop={() => void store.cancelTurn(conversationId)}
          canSend={canChat(state)}
          placeholder="Reply to Copilot…"
          models={state.copilot?.models ?? []}
          projectRoot={attachProject?.repository_path ?? null}
          addItems={items}
          error={state.sendError}
          autoFocus
        />
      </div>
    </div>
  );
}

export function ChatSurface({ onAddProject }: { onAddProject: () => void }) {
  const state = useAppState();
  const conversationId = currentConversationId(state);
  const project = state.mode === 'code' ? (state.projects.find((p) => p.id === state.activeProjectId) ?? null) : null;
  const key = composerKey(state);
  return conversationId ? (
    <ConversationView key={key} conversationId={conversationId} project={project} onAddProject={onAddProject} />
  ) : (
    <Home key={key} project={project} onAddProject={onAddProject} />
  );
}
