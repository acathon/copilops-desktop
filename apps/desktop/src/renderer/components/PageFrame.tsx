// Shared frame and helpers of the navigation pages.
import type { Conversation, CopilotStatus } from '@copilops/protocol';
import type { ReactNode } from 'react';
import type { AppState } from '../state/store';
import styles from './Pages.module.css';

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });

export function timeAgo(iso: string, now = Date.now()): string {
  const seconds = Math.round((new Date(iso).getTime() - now) / 1000);
  const abs = Math.abs(seconds);
  if (abs < 60) return relative.format(0, 'second');
  if (abs < 3600) return relative.format(Math.round(seconds / 60), 'minute');
  if (abs < 86_400) return relative.format(Math.round(seconds / 3600), 'hour');
  return relative.format(Math.round(seconds / 86_400), 'day');
}

export function scopeOf(conversation: Conversation, state: AppState): string {
  if (conversation.session_type === 'work') return 'Work';
  return state.projects.find((p) => p.id === conversation.project_id)?.name ?? 'Code';
}

export function copilotState(copilot: CopilotStatus | null, signingIn: boolean): { label: string; tone: 'good' | 'warn' | 'idle' } {
  if (!copilot) return { label: 'Checking', tone: 'idle' };
  if (!copilot.cli_available) return { label: 'CLI not found', tone: 'warn' };
  if (signingIn) return { label: 'Signing in', tone: 'idle' };
  return copilot.signed_in ? { label: 'Connected', tone: 'good' } : { label: 'Not signed in', tone: 'warn' };
}

export function PageFrame(props: { title: string; description: string; actions?: ReactNode; children: ReactNode; testId: string; wide?: boolean }) {
  return (
    <div className={styles.page} data-testid={props.testId}>
      <div className={styles.inner} data-wide={props.wide}>
        <header className={styles.header}>
          <div>
            <h1 className={styles.title}>{props.title}</h1>
            <p className={styles.description}>{props.description}</p>
          </div>
          {props.actions ? <div className={styles.actions}>{props.actions}</div> : null}
        </header>
        {props.children}
      </div>
    </div>
  );
}

export function Empty({ icon, title, body, action }: { icon: ReactNode; title: string; body: string; action?: ReactNode }) {
  return (
    <div className={styles.empty}>
      <span className={styles.emptyIcon}>{icon}</span>
      <p className={styles.emptyTitle}>{title}</p>
      <p className={styles.emptyBody}>{body}</p>
      {action}
    </div>
  );
}
