// Window-level controls shared by the sidebar and the collapsed header:
// sidebar toggle, back / forward, and the Work / Code mode switch.
import { useAppState, useStore } from '../state/store';
import { ChatIcon, ChevronLeftIcon, ChevronRightIcon, CodeIcon, SidebarIcon } from './icons';
import styles from './Chrome.module.css';

export function WindowNav() {
  const store = useStore();
  const { layout, history } = useAppState();
  const collapsed = layout.sidebarCollapsed;
  return (
    <div className={styles.windowNav}>
      <button
        type="button"
        className={styles.chromeButton}
        aria-label={collapsed ? 'Show sidebar' : 'Hide sidebar'}
        aria-expanded={!collapsed}
        onClick={() => store.setLayout({ sidebarCollapsed: !collapsed })}
        data-testid="toggle-sidebar"
      >
        <SidebarIcon size={17} />
      </button>
      <button
        type="button"
        className={styles.chromeButton}
        aria-label="Back"
        disabled={history.back.length === 0}
        onClick={store.back}
        data-testid="nav-back"
      >
        <ChevronLeftIcon size={17} />
      </button>
      <button
        type="button"
        className={styles.chromeButton}
        aria-label="Forward"
        disabled={history.forward.length === 0}
        onClick={store.forward}
        data-testid="nav-forward"
      >
        <ChevronRightIcon size={17} />
      </button>
    </div>
  );
}

const MODES = [
  { mode: 'work', label: 'Work', icon: <ChatIcon size={15} /> },
  { mode: 'code', label: 'Code', icon: <CodeIcon size={15} /> },
] as const;

export function ModeSwitch({ compact = false }: { compact?: boolean }) {
  const store = useStore();
  const { mode } = useAppState();
  return (
    // biome-ignore lint/a11y/useSemanticElements: a labelled group of toggle buttons.
    <div className={styles.modes} data-compact={compact} role="group" aria-label="Mode">
      {MODES.map((item) => (
        <button
          key={item.mode}
          type="button"
          className={styles.mode}
          aria-pressed={mode === item.mode}
          onClick={() => store.setMode(item.mode)}
          data-testid={`mode-${item.mode}`}
        >
          {item.icon}
          {item.label}
        </button>
      ))}
    </div>
  );
}
