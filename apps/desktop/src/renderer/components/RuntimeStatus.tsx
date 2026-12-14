// Runtime connection state: a compact pill in the title bar, and a banner that
// announces problems (polite while reconnecting, assertive when it failed).
import type { RuntimeStateInfo } from '../../shared/bridge';
import styles from './RuntimeStatus.module.css';

const LABELS: Record<RuntimeStateInfo['state'], string> = {
  starting: 'Starting runtime…',
  connected: 'Runtime connected',
  reconnecting: 'Reconnecting…',
  stopped: 'Runtime stopped',
  failed: 'Runtime unavailable',
};

export function RuntimeStatusPill({ runtime }: { runtime: RuntimeStateInfo }) {
  return (
    <span className={styles.pill} data-state={runtime.state} data-testid="runtime-status">
      <span className={styles.dot} aria-hidden="true" />
      {LABELS[runtime.state]}
    </span>
  );
}

export function RuntimeBanner({ runtime }: { runtime: RuntimeStateInfo }) {
  if (runtime.state === 'failed') {
    return (
      <div role="alert" className={styles.banner} data-state="failed">
        <strong>The CopilOps runtime is not available.</strong> {runtime.detail ?? ''}
      </div>
    );
  }
  return (
    <div role="status" className={styles.bannerSlot}>
      {runtime.state === 'reconnecting' ? (
        <div className={styles.banner} data-state="reconnecting">
          Connection to the runtime was lost. Reconnecting…
        </div>
      ) : null}
    </div>
  );
}
