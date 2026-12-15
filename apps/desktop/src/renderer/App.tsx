// Workspace shell: sidebar | main (integrated title bar + current view) | context panel.
import { type CSSProperties, lazy, Suspense, useEffect, useMemo, useState } from 'react';
import { ChatSurface } from './components/ChatSurface';
import { ModeSwitch, WindowNav } from './components/Chrome';
import { ContextPanel } from './components/ContextPanel';
import { PanelRightIcon } from './components/icons';
import { NewProjectDialog } from './components/NewProjectDialog';
import { PageView } from './components/Pages';
import { ProjectPanel } from './components/ProjectPanel';
import { ProjectTabs, tabId } from './components/ProjectTabs';
import { RuntimeBanner } from './components/RuntimeStatus';
import { SearchDialog } from './components/SearchDialog';
import { PAGE_INFO, Sidebar } from './components/Sidebar';
import { Splitter } from './components/Splitter';
import styles from './App.module.css';
import { SIDEBAR_BOUNDS } from './state/layout';
import { currentConversationId, useAppState, useStore } from './state/store';

// The editor is optional: its code loads when the first file is opened.
const EditorPane = lazy(() => import('./components/EditorPane').then((m) => ({ default: m.EditorPane })));

export function App() {
  const store = useStore();
  const state = useAppState();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const { layout } = state;

  const projectsById = useMemo(() => new Map(state.projects.map((p) => [p.id, p])), [state.projects]);
  const openProjects = state.openProjectIds.flatMap((id) => {
    const project = projectsById.get(id);
    return project ? [project] : [];
  });
  const activeProject = state.activeProjectId ? (projectsById.get(state.activeProjectId) ?? null) : null;
  const conversationId = currentConversationId(state);
  const conversation = conversationId ? state.conversationList.find((c) => c.id === conversationId) : undefined;
  const showTabs = state.mode === 'code' && openProjects.length > 0;
  const codeProject = state.mode === 'code' ? activeProject : null;
  const editorFile =
    codeProject && !state.page && state.openFile?.projectId === codeProject.id ? state.openFile.path : null;
  const title = state.page ? PAGE_INFO[state.page].label : state.mode === 'work' ? (conversation?.title ?? '') : '';

  useEffect(() => {
    document.documentElement.dataset.theme = state.theme;
  }, [state.theme]);

  useEffect(() => {
    const scope = state.page
      ? PAGE_INFO[state.page].label
      : state.mode === 'code'
        ? activeProject?.name
        : 'Work';
    document.title = [state.page ? null : conversation?.title, scope, 'CopilOps Desktop'].filter(Boolean).join(' · ');
  }, [state.page, state.mode, conversation?.title, activeProject?.name]);

  // Ctrl+K search · Ctrl+N new conversation · Ctrl+Tab / Ctrl+W project tabs · Alt+←/→ back and forward.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.altKey && !event.ctrlKey && !event.metaKey) {
        if (event.key === 'ArrowLeft') {
          event.preventDefault();
          store.back();
        } else if (event.key === 'ArrowRight') {
          event.preventDefault();
          store.forward();
        }
        return;
      }
      if (!event.ctrlKey || event.altKey || event.metaKey) return;
      const key = event.key.toLowerCase();
      const current = store.getState();
      if (key === 'k' && !event.shiftKey) {
        event.preventDefault();
        setSearchOpen(true);
      } else if (key === 'n' && !event.shiftKey) {
        event.preventDefault();
        store.newConversation();
      } else if (event.key === 'Tab' && current.mode === 'code') {
        event.preventDefault();
        store.cycleProject(event.shiftKey ? -1 : 1);
      } else if (key === 'w' && !event.shiftKey && current.mode === 'code' && current.activeProjectId) {
        event.preventDefault();
        store.closeProject(current.activeProjectId);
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
            onSearch={() => setSearchOpen(true)}
            onAddProject={() => setDialogOpen(true)}
            onToggleContext={toggleContext}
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
              <WindowNav />
              <ModeSwitch compact />
            </div>
          ) : null}
          {showTabs ? (
            <ProjectTabs
              projects={openProjects}
              activeProjectId={state.page ? null : state.activeProjectId}
              onSelect={store.openProject}
              onClose={store.closeProject}
            />
          ) : (
            <span className={styles.headerTitle} data-testid="header-title">
              {title}
            </span>
          )}
          <div className={styles.headerEnd}>
            <button
              type="button"
              className={styles.iconButton}
              aria-label={codeProject ? 'Project panel' : 'Diagnostics panel'}
              aria-expanded={!layout.contextCollapsed}
              aria-controls="context-panel"
              onClick={toggleContext}
            >
              <PanelRightIcon size={17} />
            </button>
          </div>
        </header>
        <RuntimeBanner runtime={state.runtime} />

        <main id="workspace" className={styles.workspace}>
          {state.page ? (
            <PageView page={state.page} onAddProject={() => setDialogOpen(true)} />
          ) : showTabs && activeProject ? (
            <div
              className={styles.panel}
              role="tabpanel"
              aria-labelledby={tabId(activeProject.id)}
              data-split={editorFile ? 'true' : undefined}
            >
              <div className={styles.chat}>
                <ChatSurface onAddProject={() => setDialogOpen(true)} />
              </div>
              {editorFile ? (
                <Suspense fallback={null}>
                  <EditorPane key={`${activeProject.id}:${editorFile}`} projectId={activeProject.id} path={editorFile} />
                </Suspense>
              ) : null}
            </div>
          ) : (
            <ChatSurface onAddProject={() => setDialogOpen(true)} />
          )}
        </main>
      </div>

      {codeProject ? (
        <ProjectPanel key={codeProject.id} project={codeProject} hidden={layout.contextCollapsed} />
      ) : (
        <ContextPanel
          hidden={layout.contextCollapsed}
          project={null}
          runtime={state.runtime}
          status={state.status}
          copilot={state.copilot}
          onRefresh={() => {
            if (state.runtime.state !== 'connected') return;
            void store.refreshStatus();
            void store.refreshCopilot(true);
          }}
        />
      )}
      <NewProjectDialog open={dialogOpen} onClose={() => setDialogOpen(false)} />
      <SearchDialog open={searchOpen} onClose={() => setSearchOpen(false)} />
    </div>
  );
}
