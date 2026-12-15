// Open-project tabs (WAI-ARIA tabs pattern with a roving tabindex). `focusgroup`
// would provide this natively, but it is not enabled in Electron 45's Chromium,
// so the keyboard model is implemented here: arrows/Home/End move focus, Enter
// or Space activates (switching projects is a deliberate action), Delete closes.
import type { Project } from '@copilops/protocol';
import { type KeyboardEvent, type MouseEvent, useEffect, useRef } from 'react';
import styles from './ProjectTabs.module.css';

export const tabId = (projectId: string) => `project-tab-${projectId}`;

export interface ProjectTabsProps {
  projects: Project[];
  activeProjectId: string | null;
  onSelect: (id: string) => void;
  onClose: (id: string) => void;
}

export function ProjectTabs({ projects, activeProjectId, onSelect, onClose }: ProjectTabsProps) {
  const listRef = useRef<HTMLDivElement>(null);

  // Keep the selected tab visible inside the scrollable tablist.
  useEffect(() => {
    if (!activeProjectId) return;
    listRef.current
      ?.querySelector<HTMLElement>(`#${CSS.escape(tabId(activeProjectId))}`)
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest', container: 'nearest' } as ScrollIntoViewOptions);
  }, [activeProjectId]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const tabs = [...(listRef.current?.querySelectorAll<HTMLButtonElement>('[role="tab"]') ?? [])];
    const current = tabs.indexOf(document.activeElement as HTMLButtonElement);
    if (current === -1) return;
    let next: number;
    switch (event.key) {
      case 'ArrowRight':
        next = (current + 1) % tabs.length;
        break;
      case 'ArrowLeft':
        next = (current - 1 + tabs.length) % tabs.length;
        break;
      case 'Home':
        next = 0;
        break;
      case 'End':
        next = tabs.length - 1;
        break;
      case 'Delete': {
        const id = tabs[current]?.dataset.projectId;
        if (id) onClose(id);
        event.preventDefault();
        return;
      }
      default:
        return;
    }
    event.preventDefault();
    tabs[next]?.focus();
  };

  const onAuxClick = (event: MouseEvent, id: string) => {
    if (event.button === 1) {
      event.preventDefault();
      onClose(id);
    }
  };

  return (
    <div
      ref={listRef}
      role="tablist"
      aria-label="Open projects"
      className={styles.tablist}
      onKeyDown={onKeyDown}
      data-testid="project-tabs"
    >
      {projects.map((project) => {
        const selected = project.id === activeProjectId;
        return (
          <button
            key={project.id}
            id={tabId(project.id)}
            type="button"
            role="tab"
            aria-selected={selected}
            tabIndex={selected ? 0 : -1}
            className={styles.tab}
            data-project-id={project.id}
            onClick={() => onSelect(project.id)}
            onAuxClick={(event) => onAuxClick(event, project.id)}
          >
            <span className={styles.label}>{project.name}</span>
            {/* Pointer shortcut; keyboard users press Delete (or Ctrl+W). */}
            <span
              className={styles.close}
              aria-hidden="true"
              title="Close project tab"
              onClick={(event) => {
                event.stopPropagation();
                onClose(project.id);
              }}
            >
              ×
            </span>
          </button>
        );
      })}
    </div>
  );
}
