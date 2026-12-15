// Workspace shell: sidebar | main (integrated header + project workspaces) | context panel.
import { type CSSProperties, useEffect, useMemo, useState } from 'react';
import { ContextPanel } from './components/ContextPanel';
import { Welcome } from './components/Welcome';
import { LogoMark, PanelRightIcon, SidebarIcon } from './components/icons';
import { NewProjectDialog } from './components/NewProjectDialog';
import { ProjectTabs } from './components/ProjectTabs';
import { ProjectWorkspace } from './components/ProjectWorkspace';
import { RuntimeBanner } from './components/RuntimeStatus';
import { Sidebar } from './components/Sidebar';
import { Splitter } from './components/Splitter';
import styles from './App.module.css';
import { SIDEBAR_BOUNDS } from './state/layout';
import { useAppState, useStore } from './state/store';

export function App() {
  const store = useStore();
  const state = useAppState();
  const [dialogOpen, setDialogOpen] = useState(false);
  const { layout } = state;

  const projectsById = useMemo(() => new Map(state.projects.map((p) => [p.id, p])), [state.projects]);
  const openProjects = state.openProjectIds.flatMap((id) => {
    const project = projectsById.get(id);
    return project ? [project] : [];
  });
  const activeProject = state.activeProjectId ? (projectsById.get(state.activeProjectId) ?? null) : null;
  const activeConversationId = activeProject ? (state.activeConversationByProject[activeProject.id] ?? null) : null;
  const activeConversation = activeProject
    ? (state.conversationsByProject[activeProject.id] ?? []).find((c) => c.id === activeConversationId)
    : undefined;

  useEffect(() => {
    document.documentElement.dataset.theme = state.theme;
  }, [state.theme]);

  useEffect(() => {
    const parts = [activeConversation?.title, activeProject?.name, 'CopilOps Desktop'].filter(Boolean);
    document.title = parts.join(' · ');
  }, [activeConversation?.title, activeProject?.name]);

  // Ctrl+Tab / Ctrl+Shift+Tab cycle project tabs; Ctrl+W closes the active tab; Ctrl+N starts a conversation.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return;
      const active = store.getState().activeProjectId;
      if (event.key === 'Tab') {
        event.preventDefault();
        store.cycleProject(event.shiftKey ? -1 : 1);
      } else if (!event.shiftKey && event.key.toLowerCase() === 'w' && active) {
        event.preventDefault();
        store.closeProject(active);
      } else if (!event.shiftKey && event.key.toLowerCase() === 'n' && active) {
        event.preventDefault();
        store.selectConversation(active, null);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [store]);

  const toggleContext = () => store.setLayout({ contextCollapsed: !layout.contextCollapsed });
  const gridStyle = {
    '--sidebar-width': `${layout.sidebarWidth}px`,
    '--context-width': `${layout.contextWidth}px`,
  } as CSSProperties;

  return (
    <div
      className={styles.app}
      style={gridStyle}
      data-sidebar-collapsed={layout.sidebarCollapsed}
      data-context-collapsed={layout.contextCollapsed}
    >
      {layout.sidebarCollapsed ? null : (
        <>
          <Sidebar
            projects={state.projects}
            projectsLoaded={state.projectsLoaded}
            activeProjectId={state.activeProjectId}
            conversations={activeProject ? (state.conversationsByProject[activeProject.id] ?? []) : []}
            activeConversationId={activeConversationId}
            copilot={state.copilot}
            signingIn={state.signingIn}
            runtime={state.runtime}
            theme={state.theme}
            onSignIn={() => void store.signIn()}
            onOpenProject={store.openProject}
            onAddProject={() => setDialogOpen(true)}
            onNewConversation={() => {
              if (activeProject) store.selectConversation(activeProject.id, null);
            }}
            onSelectConversation={(id) => {
              if (activeProject) store.selectConversation(activeProject.id, id);
            }}
            onToggleTheme={() => store.setTheme(state.theme === 'dark' ? 'light' : 'dark')}
            onCollapse={() => store.setLayout({ sidebarCollapsed: true })}
          />
          <Splitter
            label="Resize sidebar"
            controls="sidebar"
            side="start"
            value={layout.sidebarWidth}
            min={SIDEBAR_BOUNDS.min}
            max={SIDEBAR_BOUNDS.max}
            onChange={(sidebarWidth) => store.setLayout({ sidebarWidth })}
          />
        </>
      )}

      <div className={styles.main}>
        <header className={styles.header}>
          {layout.sidebarCollapsed ? (
            <div className={styles.headerStart}>
              <button
                type="button"
                className={styles.iconButton}
                aria-label="Show sidebar"
                onClick={() => store.setLayout({ sidebarCollapsed: false })}
              >
                <SidebarIcon />
              </button>
              <LogoMark size={20} />
            </div>
          ) : null}
          {openProjects.length > 0 ? (
            <ProjectTabs
              projects={openProjects}
              activeProjectId={state.activeProjectId}
              onSelect={store.selectProject}
              onClose={store.closeProject}
            />
          ) : (
            <span className={styles.headerTitle}>CopilOps Desktop</span>
          )}
          <div className={styles.headerEnd}>
            <button
              type="button"
              className={styles.iconButton}
              aria-label="Context panel"
              aria-expanded={!layout.contextCollapsed}
              aria-controls="context-panel"
              onClick={toggleContext}
            >
              <PanelRightIcon />
            </button>
          </div>
        </header>
        <RuntimeBanner runtime={state.runtime} />

        <main id="workspace" className={styles.workspace}>
          {openProjects.length > 0 ? (
            openProjects.map((project) => (
              <ProjectWorkspace key={project.id} project={project} selected={project.id === state.activeProjectId} />
            ))
          ) : (
            <Welcome
              hasProjects={state.projects.length > 0}
              copilot={state.copilot}
              signingIn={state.signingIn}
              connected={state.runtime.state === 'connected'}
              onSignIn={() => void store.signIn()}
              onAddProject={() => setDialogOpen(true)}
            />
          )}
        </main>
      </div>

      <ContextPanel
        hidden={layout.contextCollapsed}
        project={activeProject}
        runtime={state.runtime}
        status={state.status}
        copilot={state.copilot}
        onRefresh={() => {
          if (state.runtime.state !== 'connected') return;
          void store.refreshStatus();
          void store.refreshCopilot(true);
        }}
      />
      <NewProjectDialog open={dialogOpen} onClose={() => setDialogOpen(false)} />
    </div>
  );
}
