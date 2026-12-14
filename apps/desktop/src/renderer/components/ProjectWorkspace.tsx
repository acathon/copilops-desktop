// One project's workspace (a tab panel). Panels of open projects stay mounted and
// are only hidden, so drafts and scroll positions survive tab switches.
import type { Project } from '@copilops/protocol';
import { type FormEvent, useEffect, useId, useState } from 'react';
import { useStore } from '../state/store';
import { WarningIcon } from './icons';
import { tabId } from './ProjectTabs';
import styles from './ProjectWorkspace.module.css';

export interface ProjectWorkspaceProps {
  project: Project;
  selected: boolean;
  onClose: () => void;
}

export function ProjectWorkspace({ project, selected, onClose }: ProjectWorkspaceProps) {
  const store = useStore();
  const [draft, setDraft] = useState('');
  const [available, setAvailable] = useState<boolean | null>(null);
  const draftId = useId();
  const noteId = useId();

  useEffect(() => {
    if (!selected) return;
    let cancelled = false;
    void store.getProject(project.id).then((outcome) => {
      if (!cancelled && outcome.ok) setAvailable(outcome.result.repository_available);
    });
    return () => {
      cancelled = true;
    };
  }, [store, project.id, selected]);

  const onSubmit = (event: FormEvent) => {
    // Sending is not available until the Copilot integration exists (Phase 2).
    event.preventDefault();
  };

  return (
    <section
      role="tabpanel"
      aria-labelledby={tabId(project.id)}
      hidden={!selected}
      className={styles.panel}
      data-testid={`workspace-${project.id}`}
    >
      <div className={styles.inner}>
        <header className={styles.header}>
          <div className={styles.titles}>
            <h2 className={styles.name}>{project.name}</h2>
            <p className={styles.path}>{project.repository_path}</p>
          </div>
          <button type="button" className="btn" onClick={onClose}>
            Close tab
          </button>
        </header>

        {available === false ? (
          <p className={styles.warning} role="status">
            <WarningIcon /> This project's folder can no longer be found. Check that the drive is connected.
          </p>
        ) : null}

        <div className={styles.conversation}>
          <div className={styles.empty}>
            <h3>No conversations yet</h3>
            <p>
              Conversations with Copilot agents arrive with the Copilot integration (Phase 2). Anything you type below
              is kept as a draft for this project while the app is open.
            </p>
          </div>
        </div>

        <form className={styles.composer} onSubmit={onSubmit}>
          <label htmlFor={draftId} className="visually-hidden">
            Message draft for {project.name}
          </label>
          <textarea
            id={draftId}
            className={styles.input}
            rows={3}
            value={draft}
            placeholder="Describe a task for this project…"
            onChange={(event) => setDraft(event.target.value)}
            data-testid="composer-draft"
          />
          <div className={styles.composerFooter}>
            <span id={noteId} className={styles.note}>
              Sending becomes available with the Copilot integration.
            </span>
            <button type="submit" className="btn btn-primary" aria-disabled="true" aria-describedby={noteId}>
              Send
            </button>
          </div>
        </form>
      </div>
    </section>
  );
}
