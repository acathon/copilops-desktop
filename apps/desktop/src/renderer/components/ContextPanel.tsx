// Right-hand contextual panel: details of the active project and of the runtime.
import type { Project, StatusResult } from '@copilops/protocol';
import type { RuntimeStateInfo } from '../../shared/bridge';
import styles from './ContextPanel.module.css';

export interface ContextPanelProps {
  hidden: boolean;
  project: Project | null;
  runtime: RuntimeStateInfo;
  status: StatusResult | null;
  onRefreshStatus: () => void;
}

function formatUptime(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = seconds % 60;
  return h > 0 ? `${h} h ${m} min` : m > 0 ? `${m} min ${s} s` : `${s} s`;
}

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export function ContextPanel({ hidden, project, runtime, status, onRefreshStatus }: ContextPanelProps) {
  return (
    <aside id="context-panel" aria-label="Context" hidden={hidden} className={styles.panel}>
      <section className={styles.section} aria-labelledby="context-project">
        <h2 id="context-project" className={styles.heading}>
          Project
        </h2>
        {project ? (
          <dl className={styles.list}>
            <dt>Name</dt>
            <dd>{project.name}</dd>
            <dt>Folder</dt>
            <dd className={styles.mono}>{project.repository_path}</dd>
            {project.description ? (
              <>
                <dt>Description</dt>
                <dd>{project.description}</dd>
              </>
            ) : null}
            <dt>Added</dt>
            <dd>{dateFormat.format(new Date(project.created_at))}</dd>
            <dt>Project ID</dt>
            <dd className={styles.mono}>{project.id}</dd>
          </dl>
        ) : (
          <p className={styles.muted}>Open a project to see its details.</p>
        )}
      </section>

      <section className={styles.section} aria-labelledby="context-runtime">
        <div className={styles.sectionHeader}>
          <h2 id="context-runtime" className={styles.heading}>
            Runtime
          </h2>
          <button
            type="button"
            className="btn btn-ghost"
            onClick={onRefreshStatus}
            aria-disabled={runtime.state !== 'connected' ? 'true' : undefined}
          >
            Refresh
          </button>
        </div>
        {status && runtime.state === 'connected' ? (
          <dl className={styles.list}>
            <dt>Version</dt>
            <dd>{status.runtime_version}</dd>
            <dt>Protocol</dt>
            <dd>v{status.protocol_version}</dd>
            <dt>Database schema</dt>
            <dd>v{status.schema_version}</dd>
            <dt>Projects</dt>
            <dd>{status.project_count}</dd>
            <dt>Uptime</dt>
            <dd>{formatUptime(status.uptime_ms)}</dd>
            <dt>Last event</dt>
            <dd>#{status.latest_event_seq}</dd>
          </dl>
        ) : (
          <p className={styles.muted}>{runtime.state === 'connected' ? 'Loading…' : 'Not connected.'}</p>
        )}
      </section>
    </aside>
  );
}
