// Runtime connection state: a compact pill in the title bar, and a banner that
// announces problems (polite while reconnecting, assertive when it failed).
import type { RuntimeStateInfo } from '../../shared/bridge';
import styles from './RuntimeStatus.module.css';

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
