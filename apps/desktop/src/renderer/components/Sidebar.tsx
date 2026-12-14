// Compact navigation sidebar (Claude / Vibe composition): window controls, the
// Work / Code switch, primary destinations, pinned projects, recents and the
// account row with settings.
import type { Conversation, Project } from '@copilops/protocol';
import { type ReactNode, useId, useState } from 'react';
import {
  type AppState,
  conversationsOfProject,
  currentConversationId,
  type Page,
  projectsByRecency,
  useAppState,
  useStore,
  workConversations,
} from '../state/store';
import { ModeSwitch, WindowNav } from './Chrome';
import {
  AgentsIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  FolderIcon,
  GitHubIcon,
  IntegrationsIcon,
  LibraryIcon,
  MoonIcon,
  PanelRightIcon,
  PinIcon,
  PlusIcon,
  SearchIcon,
  SkillsIcon,
  SunIcon,
  TasksIcon,
} from './icons';
import { Menu } from './Menu';
import styles from './Sidebar.module.css';

const RECENT_LIMIT = 40;
const RECENT_PROJECT_LIMIT = 8;

export const PAGE_INFO: Record<Page, { label: string; icon: ReactNode }> = {
  projects: { label: 'Projects', icon: <FolderIcon size={17} /> },
  library: { label: 'Library', icon: <LibraryIcon size={17} /> },
  agents: { label: 'Agents', icon: <AgentsIcon size={17} /> },
  tasks: { label: 'Tasks', icon: <TasksIcon size={17} /> },
  integrations: { label: 'Integrations', icon: <IntegrationsIcon size={17} /> },
  skills: { label: 'Skills', icon: <SkillsIcon size={17} /> },
};
const NAV_PAGES: Page[] = ['projects', 'library', 'agents', 'tasks', 'integrations', 'skills'];

function Section({ title, empty, count, children }: { title: string; empty: string; count: number; children: ReactNode }) {
  const [open, setOpen] = useState(true);
  const id = useId();
  return (
    <section className={styles.section} aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`} className={styles.sectionTitle}>
        <button type="button" aria-expanded={open} aria-controls={`${id}-body`} onClick={() => setOpen(!open)}>
          {title}
          <ChevronRightIcon size={12} />
        </button>
      </h2>
      <div id={`${id}-body`} hidden={!open}>
        {count > 0 ? children : <p className={styles.empty}>{empty}</p>}
      </div>
    </section>
  );
}

function ConversationItems({ list, state }: { list: Conversation[]; state: AppState }) {
  const store = useStore();
  const current = state.page ? null : currentConversationId(state);
  return (
    <ul className={styles.items}>
      {list.slice(0, RECENT_LIMIT).map((conversation) => (
        <li key={conversation.id}>
          <button
            type="button"
            className={styles.item}
            aria-current={conversation.id === current ? 'page' : undefined}
            title={conversation.title}
            onClick={() => store.openConversation(conversation)}
            data-testid="conversation-item"
          >
            <span className={styles.itemLabel}>{conversation.title}</span>
            {state.conversations[conversation.id]?.streaming ? (
              <span className={styles.live} role="img" aria-label="Responding" />
            ) : null}
          </button>
        </li>
      ))}
    </ul>
  );
}

function ProjectItems({ list, state }: { list: Project[]; state: AppState }) {
  const store = useStore();
  return (
    <ul className={styles.items}>
      {list.map((project) => (
        <li key={project.id} className={styles.projectRow}>
          <button
            type="button"
            className={styles.item}
            aria-current={state.mode === 'code' && !state.page && state.activeProjectId === project.id ? 'true' : undefined}
            title={project.repository_path}
            onClick={() => store.openProject(project.id)}
            data-testid="project-item"
          >
            <FolderIcon size={15} />
            <span className={styles.itemLabel}>{project.name}</span>
          </button>
          <button
            type="button"
            className={styles.pin}
            aria-label={project.pinned ? `Unpin ${project.name}` : `Pin ${project.name}`}
            aria-pressed={project.pinned}
            onClick={() => void store.setPinned(project.id, !project.pinned)}
          >
            <PinIcon size={14} />
          </button>
        </li>
      ))}
    </ul>
  );
}

function initials(name: string): string {
  const parts = name.split(/[\s._-]+/).filter(Boolean);
  return ((parts[0]?.[0] ?? '') + (parts[1]?.[0] ?? '')).toUpperCase() || name.slice(0, 2).toUpperCase();
}

function accountStatus(state: AppState): string {
  if (state.runtime.state !== 'connected') return state.runtime.state === 'starting' ? 'Starting…' : 'Runtime offline';
  if (!state.copilot) return 'Checking GitHub Copilot…';
  if (!state.copilot.cli_available) return 'Copilot CLI not found';
  if (state.signingIn) return 'Signing in…';
  return state.copilot.signed_in ? 'GitHub Copilot' : 'Not signed in';
}

function AccountFooter({ onToggleContext }: { onToggleContext: () => void }) {
  const store = useStore();
  const state = useAppState();
  const { copilot, theme } = state;
  const signedIn = Boolean(copilot?.signed_in);
  const login = signedIn ? (copilot?.login ?? null) : null;
  const name = login ?? 'GitHub Copilot';
  const canSignIn = state.runtime.state === 'connected' && Boolean(copilot?.cli_available) && !signedIn;
  return (
    <footer className={styles.footer} data-testid="account" data-runtime-state={state.runtime.state}>
      <Menu
        label="Account and settings"
        placement="above"
        triggerClassName={styles.account}
        testId="account-menu"
        trigger={
          <>
            <span className={styles.avatar} aria-hidden="true">
              {login ? initials(login) : <GitHubIcon size={16} />}
            </span>
            <span className={styles.who}>
              <span className={styles.name}>{name}</span>
              <span className={styles.status}>{accountStatus(state)}</span>
            </span>
            <ChevronDownIcon size={14} />
          </>
        }
        header={
          <div className={styles.menuHeader}>
            <span className={styles.menuName}>{login ? `Signed in as ${login}` : 'Not signed in'}</span>
            <span className={styles.menuDetail}>
              {copilot?.cli_version ? `Copilot CLI ${copilot.cli_version}` : 'GitHub Copilot'}
            </span>
          </div>
        }
        sections={[
          {
            items: [
              ...(signedIn
                ? []
                : [
                    {
                      key: 'sign-in',
                      label: state.signingIn ? 'Finish signing in in your browser' : 'Sign in with GitHub',
                      icon: <GitHubIcon size={16} />,
                      disabled: !canSignIn || state.signingIn,
                      onSelect: () => void store.signIn(),
                      testId: 'menu-sign-in',
                    },
                  ]),
              {
                key: 'integrations',
                label: 'Integrations',
                icon: <IntegrationsIcon size={16} />,
                onSelect: () => store.openPage('integrations'),
              },
              {
                key: 'diagnostics',
                label: state.layout.contextCollapsed ? 'Show diagnostics' : 'Hide diagnostics',
                icon: <PanelRightIcon size={16} />,
                onSelect: onToggleContext,
              },
            ],
          },
          {
            label: 'Theme',
            items: [
              { key: 'light', label: 'Light', checked: theme === 'light', onSelect: () => store.setTheme('light') },
              { key: 'dark', label: 'Dark', checked: theme === 'dark', onSelect: () => store.setTheme('dark') },
            ],
          },
        ]}
      />
      <button
        type="button"
        className={styles.iconButton}
        aria-label={theme === 'dark' ? 'Use light theme' : 'Use dark theme'}
        onClick={() => store.setTheme(theme === 'dark' ? 'light' : 'dark')}
        data-testid="theme-toggle"
      >
        {theme === 'dark' ? <SunIcon size={17} /> : <MoonIcon size={17} />}
      </button>
    </footer>
  );
}

export interface SidebarProps {
  onSearch: () => void;
  onAddProject: () => void;
  onToggleContext: () => void;
}

export function Sidebar({ onSearch, onAddProject, onToggleContext }: SidebarProps) {
  const store = useStore();
  const state = useAppState();
  const pinned = state.projects.filter((p) => p.pinned);
  const recentProjects = projectsByRecency(state)
    .filter((p) => !p.pinned)
    .slice(0, RECENT_PROJECT_LIMIT);
  const activeProject = state.projects.find((p) => p.id === state.activeProjectId) ?? null;
  const recents =
    state.mode === 'work'
      ? workConversations(state)
      : activeProject
        ? conversationsOfProject(state, activeProject.id)
        : state.conversationList.filter((c) => c.session_type === 'code');
  const onHome = !state.page && currentConversationId(state) === null;

  return (
    <aside id="sidebar" className={styles.sidebar} aria-label="Sidebar" data-testid="sidebar">
      <div className={styles.titleRow}>
        <WindowNav />
      </div>
      <div className={styles.modeRow}>
        <ModeSwitch />
      </div>

      <nav aria-label="Main" className={styles.nav}>
        <ul>
          <li>
            <button
              type="button"
              className={styles.navItem}
              data-variant="new"
              aria-current={onHome ? 'page' : undefined}
              onClick={store.newConversation}
              data-testid="nav-new"
            >
              <PlusIcon size={17} />
              <span>New {state.mode === 'work' ? 'chat' : 'conversation'}</span>
              <kbd className={styles.kbd}>Ctrl N</kbd>
            </button>
          </li>
          <li>
            <button type="button" className={styles.navItem} onClick={onSearch} data-testid="nav-search">
              <SearchIcon size={17} />
              <span>Search</span>
              <kbd className={styles.kbd}>Ctrl K</kbd>
            </button>
          </li>
          {NAV_PAGES.map((page) => (
            <li key={page}>
              <button
                type="button"
                className={styles.navItem}
                aria-current={state.page === page ? 'page' : undefined}
                onClick={() => store.openPage(page)}
                data-testid={`nav-${page}`}
              >
                {PAGE_INFO[page].icon}
                <span>{PAGE_INFO[page].label}</span>
              </button>
            </li>
          ))}
        </ul>
      </nav>

      <div className={styles.lists}>
        <Section title="Pinned" count={pinned.length} empty="Pin a project to keep it here.">
          <ProjectItems list={pinned} state={state} />
        </Section>
        <Section
          title={state.mode === 'code' && activeProject ? `Recents · ${activeProject.name}` : 'Recents'}
          count={recents.length}
          empty={state.mode === 'work' ? 'Your chats will appear here.' : 'Conversations in this project will appear here.'}
        >
          <ConversationItems list={recents} state={state} />
        </Section>
        {state.mode === 'code' ? (
          <Section title="Recent projects" count={recentProjects.length + 1} empty="">
            <ProjectItems list={recentProjects} state={state} />
            <button type="button" className={`${styles.item} ${styles.addProject}`} onClick={onAddProject} data-testid="sidebar-add-project">
              <PlusIcon size={15} />
              <span className={styles.itemLabel}>Add project</span>
            </button>
          </Section>
        ) : null}
      </div>

      <AccountFooter onToggleContext={onToggleContext} />
    </aside>
  );
}
