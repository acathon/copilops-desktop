// Right-hand contextual panel (closed by default): project details, the Copilot
// connection, and runtime diagnostics tucked into a disclosure.
import type { CopilotStatus, Project, StatusResult } from '@copilops/protocol';
import type { RuntimeStateInfo } from '../../shared/bridge';
import styles from './ContextPanel.module.css';

export interface ContextPanelProps {
  hidden: boolean;
  project: Project | null;
  runtime: RuntimeStateInfo;
  status: StatusResult | null;
  copilot: CopilotStatus | null;
  onRefresh: () => void;
}

function formatUptime(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return h > 0 ? `${h} h ${m} min` : m > 0 ? `${m} min` : `${seconds % 60} s`;
}

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' });

export function ContextPanel({ hidden, project, runtime, status, copilot, onRefresh }: ContextPanelProps) {
  const connected = runtime.state === 'connected';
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
                <dt>About</dt>
                <dd>{project.description}</dd>
              </>
            ) : null}
            <dt>Added</dt>
            <dd>{dateFormat.format(new Date(project.created_at))}</dd>
          </dl>
        ) : (
          <p className={styles.muted}>Open a project to see its details.</p>
        )}
      </section>

      <section className={styles.section} aria-labelledby="context-copilot">
        <h2 id="context-copilot" className={styles.heading}>
          GitHub Copilot
        </h2>
        {copilot ? (
          <dl className={styles.list}>
            <dt>Account</dt>
            <dd>{copilot.signed_in ? (copilot.login ?? 'Signed in') : 'Not signed in'}</dd>
            <dt>Models</dt>
            <dd>{copilot.models.length}</dd>
            <dt>CLI</dt>
            <dd>{copilot.cli_version ?? 'Not found'}</dd>
            <dt>Tools</dt>
            <dd>Disabled until the CopilOps permission harness ships</dd>
          </dl>
        ) : (
          <p className={styles.muted}>{connected ? 'Checking…' : 'Not connected.'}</p>
        )}
        <button
          type="button"
          className="btn"
          onClick={onRefresh}
          aria-disabled={connected ? undefined : 'true'}
        >
          Refresh
        </button>
      </section>

      <details className={styles.section}>
        <summary className={styles.summary}>Diagnostics</summary>
        {status && connected ? (
          <dl className={styles.list}>
            <dt>Runtime</dt>
            <dd>{status.runtime_version}</dd>
            <dt>Protocol</dt>
            <dd>v{status.protocol_version}</dd>
            <dt>Schema</dt>
            <dd>v{status.schema_version}</dd>
            <dt>Uptime</dt>
            <dd>{formatUptime(status.uptime_ms)}</dd>
            <dt>Last event</dt>
            <dd>#{status.latest_event_seq}</dd>
          </dl>
        ) : (
          <p className={styles.muted}>Not connected.</p>
        )}
      </details>
    </aside>
  );
}
