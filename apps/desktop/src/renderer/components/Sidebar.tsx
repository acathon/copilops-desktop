// Primary navigation: actions, projects, the active project's conversations,
// and an account footer (Copilot sign-in state, runtime health, theme).
import type { Conversation, CopilotStatus, Project } from '@copilops/protocol';
import type { RuntimeStateInfo, ThemeName } from '../../shared/bridge';
import {
  ChatIcon,
  FolderIcon,
  FolderPlusIcon,
  GitHubIcon,
  LogoMark,
  MoonIcon,
  NewChatIcon,
  SidebarIcon,
  SunIcon,
} from './icons';
import styles from './Sidebar.module.css';

export interface SidebarProps {
  projects: Project[];
  projectsLoaded: boolean;
  activeProjectId: string | null;
  conversations: Conversation[];
  activeConversationId: string | null;
  copilot: CopilotStatus | null;
  signingIn: boolean;
  runtime: RuntimeStateInfo;
  theme: ThemeName;
  onSignIn: () => void;
  onOpenProject: (id: string) => void;
  onAddProject: () => void;
  onNewConversation: () => void;
  onSelectConversation: (id: string) => void;
  onToggleTheme: () => void;
  onCollapse: () => void;
}

function accountLine(copilot: CopilotStatus | null, runtime: RuntimeStateInfo): { text: string; state: string } {
  if (runtime.state !== 'connected') {
    return { text: runtime.state === 'failed' ? 'Runtime unavailable' : 'Connecting…', state: 'warning' };
  }
  if (!copilot) return { text: 'Checking Copilot…', state: 'pending' };
  if (!copilot.cli_available) return { text: 'Copilot CLI not found', state: 'warning' };
  if (!copilot.signed_in) return { text: 'Not signed in', state: 'warning' };
  return { text: 'GitHub Copilot', state: 'ok' };
}

export function Sidebar(props: SidebarProps) {
  const { projects, projectsLoaded, activeProjectId, conversations, activeConversationId, copilot, runtime, theme } = props;
  const account = accountLine(copilot, runtime);
  const login = copilot?.signed_in ? (copilot.login ?? null) : null;
  const initials = login ? login.replace(/[^a-z0-9]/gi, '').slice(0, 2).toUpperCase() || '?' : '';
  const canSignIn = runtime.state === 'connected' && Boolean(copilot?.cli_available) && !copilot?.signed_in;

  return (
    <nav id="sidebar" aria-label="Primary" className={styles.sidebar}>
      <div className={styles.top}>
        <div className={styles.brand}>
          <LogoMark />
          <span className={styles.wordmark}>CopilOps</span>
        </div>
        <button type="button" className={styles.iconButton} aria-label="Hide sidebar" onClick={props.onCollapse}>
          <SidebarIcon />
        </button>
      </div>

      <div className={styles.actions}>
        <button
          type="button"
          className={styles.action}
          onClick={props.onNewConversation}
          aria-disabled={activeProjectId ? undefined : 'true'}
          aria-describedby={activeProjectId ? undefined : 'new-conversation-hint'}
        >
          <NewChatIcon />
          New conversation
        </button>
        <button type="button" className={styles.action} onClick={props.onAddProject}>
          <FolderPlusIcon />
          Add project
        </button>
        {activeProjectId ? null : (
          <p id="new-conversation-hint" className="visually-hidden">
            Add or open a project first.
          </p>
        )}
      </div>

      <div className={styles.scroll}>
        <h2 id="projects-heading" className={styles.heading}>
          Projects
        </h2>
        {!projectsLoaded ? (
          <p className={styles.muted}>Loading…</p>
        ) : projects.length === 0 ? (
          <p className={styles.muted}>No projects yet.</p>
        ) : (
          <ul aria-labelledby="projects-heading" className={styles.list} data-testid="project-list">
            {projects.map((project) => (
              <li key={project.id}>
                <button
                  type="button"
                  className={styles.item}
                  aria-current={project.id === activeProjectId ? 'true' : undefined}
                  onClick={() => props.onOpenProject(project.id)}
                >
                  <FolderIcon />
                  <span className={styles.label}>{project.name}</span>
                </button>
              </li>
            ))}
          </ul>
        )}

        {activeProjectId ? (
          <>
            <h2 id="conversations-heading" className={styles.heading}>
              Conversations
            </h2>
            {conversations.length === 0 ? (
              <p className={styles.muted}>No conversations yet.</p>
            ) : (
              <ul aria-labelledby="conversations-heading" className={styles.list} data-testid="conversation-list">
                {conversations.map((conversation) => (
                  <li key={conversation.id}>
                    <button
                      type="button"
                      className={`${styles.item} ${styles.conversation}`}
                      aria-current={conversation.id === activeConversationId ? 'true' : undefined}
                      onClick={() => props.onSelectConversation(conversation.id)}
                    >
                      <ChatIcon />
                      <span className={styles.label}>{conversation.title}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </>
        ) : null}
      </div>

      {/* Account status: plain information, not a control. */}
      <div className={styles.footer}>
        <div className={styles.account} data-testid="account" data-runtime-state={runtime.state}>
          <span className={styles.avatar} data-signed-in={login ? 'true' : 'false'} aria-hidden="true">
            {login ? initials : <GitHubIcon />}
          </span>
          <span className={styles.accountText}>
            <span className={styles.accountName} data-testid="account-name">
              {login ?? 'GitHub Copilot'}
            </span>
            <span className={styles.accountStatus} data-state={account.state} data-testid="runtime-status">
              <span className={styles.dot} aria-hidden="true" />
              {account.text}
            </span>
          </span>
        </div>
        {canSignIn ? (
          <button
            type="button"
            className={styles.signIn}
            aria-disabled={props.signingIn ? 'true' : undefined}
            onClick={() => {
              if (!props.signingIn) props.onSignIn();
            }}
          >
            {props.signingIn ? 'Waiting…' : 'Sign in'}
          </button>
        ) : null}
        <button
          type="button"
          className={styles.iconButton}
          aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
          onClick={props.onToggleTheme}
        >
          {theme === 'dark' ? <SunIcon /> : <MoonIcon />}
        </button>
      </div>
    </nav>
  );
}
