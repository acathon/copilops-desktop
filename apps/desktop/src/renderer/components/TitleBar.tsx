import type { RuntimeStateInfo } from '../../shared/bridge';
import { LogoMark, PanelRightIcon } from './icons';
import { RuntimeStatusPill } from './RuntimeStatus';
import styles from './TitleBar.module.css';

export interface TitleBarProps {
  runtime: RuntimeStateInfo;
  activeProjectName: string | null;
  contextCollapsed: boolean;
  onToggleContext: () => void;
}

export function TitleBar({ runtime, activeProjectName, contextCollapsed, onToggleContext }: TitleBarProps) {
  return (
    <header className={styles.titlebar}>
      <div className={styles.brand}>
        <LogoMark />
        <h1 className={styles.title}>CopilOps Desktop</h1>
      </div>
      <p className={styles.context}>{activeProjectName ?? ''}</p>
      <div className={styles.actions}>
        <RuntimeStatusPill runtime={runtime} />
        <button
          type="button"
          className={`btn btn-ghost ${styles.iconButton}`}
          aria-label="Context panel"
          aria-expanded={!contextCollapsed}
          aria-controls="context-panel"
          onClick={onToggleContext}
        >
          <PanelRightIcon />
        </button>
      </div>
    </header>
  );
}
