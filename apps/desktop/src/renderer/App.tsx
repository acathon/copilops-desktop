// Three-panel workspace: sidebar | project workspace | context panel.
import { type CSSProperties, useEffect, useMemo, useState } from 'react';
import { ContextPanel } from './components/ContextPanel';
import { NewProjectDialog } from './components/NewProjectDialog';
import { ProjectTabs } from './components/ProjectTabs';
import { ProjectWorkspace } from './components/ProjectWorkspace';
import { RuntimeBanner } from './components/RuntimeStatus';
import { Sidebar } from './components/Sidebar';
import { Splitter } from './components/Splitter';
import { TitleBar } from './components/TitleBar';
import styles from './App.module.css';
import { CONTEXT_BOUNDS, SIDEBAR_BOUNDS } from './state/layout';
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

  useEffect(() => {
    document.title = activeProject ? `${activeProject.name} · CopilOps Desktop` : 'CopilOps Desktop';
  }, [activeProject]);

  // Ctrl+Tab / Ctrl+Shift+Tab cycle project tabs; Ctrl+W closes the active tab.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return;
      if (event.key === 'Tab') {
        event.preventDefault();
        store.cycleProject(event.shiftKey ? -1 : 1);
      } else if (!event.shiftKey && event.key.toLowerCase() === 'w') {
        const active = store.getState().activeProjectId;
        if (active) {
          event.preventDefault();
          store.closeProject(active);
        }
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
    <div className={styles.app}>
      <TitleBar
        runtime={state.runtime}
        activeProjectName={activeProject?.name ?? null}
        contextCollapsed={layout.contextCollapsed}
        onToggleContext={toggleContext}
      />
      <RuntimeBanner runtime={state.runtime} />
      <div className={styles.body} style={gridStyle} data-context-collapsed={layout.contextCollapsed}>
        <Sidebar
          projects={state.projects}
          projectsLoaded={state.projectsLoaded}
          activeProjectId={state.activeProjectId}
          onOpenProject={store.openProject}
          onAddProject={() => setDialogOpen(true)}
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
        <main id="workspace" className={styles.main}>
          {openProjects.length > 0 ? (
            <>
              <ProjectTabs
                projects={openProjects}
                activeProjectId={state.activeProjectId}
                onSelect={store.selectProject}
                onClose={store.closeProject}
              />
              <div className={styles.panels}>
                {openProjects.map((project) => (
                  <ProjectWorkspace
                    key={project.id}
                    project={project}
                    selected={project.id === state.activeProjectId}
                    onClose={() => store.closeProject(project.id)}
                  />
                ))}
              </div>
            </>
          ) : (
            <div className={styles.welcome}>
              <h2>Welcome to CopilOps Desktop</h2>
              <p>
                Add a project folder to get started. Conversations, agents and tasks arrive in the next phases; this
                build covers the desktop foundation.
              </p>
              <button type="button" className="btn btn-primary" onClick={() => setDialogOpen(true)}>
                Add project
              </button>
            </div>
          )}
        </main>
        {layout.contextCollapsed ? null : (
          <Splitter
            label="Resize context panel"
            controls="context-panel"
            side="end"
            value={layout.contextWidth}
            min={CONTEXT_BOUNDS.min}
            max={CONTEXT_BOUNDS.max}
            onChange={(contextWidth) => store.setLayout({ contextWidth })}
            onToggle={toggleContext}
          />
        )}
        <ContextPanel
          hidden={layout.contextCollapsed}
          project={activeProject}
          runtime={state.runtime}
          status={state.status}
          onRefreshStatus={() => {
            if (state.runtime.state === 'connected') void store.refreshStatus();
          }}
        />
      </div>
      <NewProjectDialog open={dialogOpen} onClose={() => setDialogOpen(false)} />
    </div>
  );
}
