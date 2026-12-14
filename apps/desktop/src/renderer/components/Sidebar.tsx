// Primary navigation. Areas that later phases deliver are listed but disabled,
// with their phase shown, so nothing pretends to work before it exists.
import type { Project } from '@copilops/protocol';
import type { ReactNode } from 'react';
import { AgentsIcon, ChatIcon, FolderIcon, PlugIcon, PlusIcon, SettingsIcon, SparkIcon, TasksIcon } from './icons';
import styles from './Sidebar.module.css';

interface PlannedArea {
  id: string;
  label: string;
  phase: number;
  icon: ReactNode;
}

const PLANNED: PlannedArea[] = [
  { id: 'conversations', label: 'Conversations', phase: 2, icon: <ChatIcon /> },
  { id: 'tasks', label: 'Tasks', phase: 4, icon: <TasksIcon /> },
  { id: 'agents', label: 'Agents', phase: 6, icon: <AgentsIcon /> },
  { id: 'integrations', label: 'Integrations', phase: 7, icon: <PlugIcon /> },
  { id: 'skills', label: 'Skills', phase: 7, icon: <SparkIcon /> },
  { id: 'settings', label: 'Settings', phase: 3, icon: <SettingsIcon /> },
];

export interface SidebarProps {
  projects: Project[];
  projectsLoaded: boolean;
  activeProjectId: string | null;
  onOpenProject: (id: string) => void;
  onAddProject: () => void;
}

export function Sidebar({ projects, projectsLoaded, activeProjectId, onOpenProject, onAddProject }: SidebarProps) {
  return (
    <nav id="sidebar" aria-label="Primary" className={styles.sidebar}>
      <div className={styles.section}>
        <h2 id="projects-heading" className={styles.heading}>
          Projects
        </h2>
        <button type="button" className={`btn btn-ghost ${styles.addButton}`} aria-label="Add project" onClick={onAddProject}>
          <PlusIcon />
        </button>
      </div>
      {!projectsLoaded ? (
        <p className={styles.muted}>Loading projects…</p>
      ) : projects.length === 0 ? (
        <div className={styles.empty}>
          <p className={styles.muted}>No projects yet.</p>
          <button type="button" className="btn btn-primary" onClick={onAddProject}>
            Add project
          </button>
        </div>
      ) : (
        <ul aria-labelledby="projects-heading" className={styles.list} data-testid="project-list">
          {projects.map((project) => (
            <li key={project.id}>
              <button
                type="button"
                className={styles.item}
                aria-current={project.id === activeProjectId ? 'true' : undefined}
                onClick={() => onOpenProject(project.id)}
              >
                <FolderIcon />
                <span className={styles.itemLabel}>{project.name}</span>
              </button>
            </li>
          ))}
        </ul>
      )}

      <div className={styles.section}>
        <h2 id="planned-heading" className={styles.heading}>
          Coming next
        </h2>
      </div>
      <ul aria-labelledby="planned-heading" className={styles.list}>
        {PLANNED.map((area) => (
          <li key={area.id}>
            <button
              type="button"
              className={styles.item}
              aria-disabled="true"
              aria-describedby={`planned-${area.id}`}
            >
              {area.icon}
              <span className={styles.itemLabel}>{area.label}</span>
              <span id={`planned-${area.id}`} className={styles.phase}>
                Phase {area.phase}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </nav>
  );
}
