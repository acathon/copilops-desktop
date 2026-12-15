// Agent tool activity inside a reply: one quiet line per call, and a review card
// with the diff and Approve / Reject for changes that wait for the user.
import type { Approval, ToolActivity } from '@copilops/protocol';
import { useState } from 'react';
import { useAppState, useStore } from '../state/store';
import { DiffView } from './DiffView';
import { Markdown } from './Markdown';
import { CheckIcon, ChevronRightIcon, CloseIcon, FileIcon, PlanIcon, WarningIcon } from './icons';
import styles from './ActivityList.module.css';

const STATUS_LABEL: Record<ToolActivity['status'], string> = {
  running: 'Running',
  awaiting_approval: 'Waiting for review',
  succeeded: 'Done',
  failed: 'Failed',
  denied: 'Not applied',
};

function StatusIcon({ status }: { status: ToolActivity['status'] }) {
  if (status === 'running') return <span className={styles.spinner} aria-hidden="true" />;
  if (status === 'succeeded') return <CheckIcon size={14} />;
  if (status === 'failed') return <WarningIcon />;
  if (status === 'denied') return <CloseIcon size={13} />;
  return <span className={styles.dot} aria-hidden="true" />;
}

/** The review card for an approval listed outside its conversation. */
export function approvalActivity(approval: Approval): ToolActivity {
  return {
    id: approval.id,
    tool: approval.tool,
    title: approval.title,
    status: 'awaiting_approval',
    detail: null,
    approval_id: approval.id,
    diff: approval.diff ?? null,
    details: approval.details ?? null,
  };
}

export function ReviewCard({ activity }: { activity: ToolActivity }) {
  const store = useStore();
  const { approvals } = useAppState();
  const [busy, setBusy] = useState<'approve' | 'reject' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const approval = activity.approval_id ? approvals[activity.approval_id] : undefined;
  const pending = !approval || approval.status === 'pending';

  const decide = async (decision: 'approve' | 'reject') => {
    if (!activity.approval_id) return;
    setBusy(decision);
    setError(null);
    const outcome = await store.decideApproval(activity.approval_id, decision);
    setBusy(null);
    if (!outcome.ok) setError(outcome.error.message);
  };

  return (
    <section className={styles.review} aria-label={`Review: ${activity.title}`} data-testid="approval-card">
      <header className={styles.reviewHeader}>
        {activity.diff ? <FileIcon size={15} /> : <PlanIcon size={15} />}
        <span className={styles.reviewTitle}>{activity.title}</span>
        <span className={styles.reviewHint}>
          {approval?.agent_name ?? 'The agent'} {activity.diff ? 'wants to make this change' : 'proposes this plan'}
        </span>
      </header>
      {activity.diff ? <DiffView diff={activity.diff} maxHeight={320} /> : null}
      {activity.details ? <Markdown text={activity.details} /> : null}
      {error ? (
        <p className={styles.error} role="alert">
          {error}
        </p>
      ) : null}
      <div className={styles.reviewActions}>
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => void decide('approve')}
          aria-disabled={!pending || busy !== null ? 'true' : undefined}
          disabled={!pending || busy !== null}
          data-testid="approve-change"
        >
          <CheckIcon size={14} />
          {busy === 'approve' ? 'Applying…' : activity.diff ? 'Approve' : 'Approve plan'}
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => void decide('reject')}
          disabled={!pending || busy !== null}
          data-testid="reject-change"
        >
          {busy === 'reject' ? 'Rejecting…' : 'Reject'}
        </button>
      </div>
    </section>
  );
}

function ActivityRow({ activity }: { activity: ToolActivity }) {
  const [open, setOpen] = useState(false);
  const expandable = Boolean(activity.diff) && activity.status !== 'awaiting_approval';
  return (
    <li className={styles.row} data-status={activity.status} data-testid="tool-activity">
      <button
        type="button"
        className={styles.summary}
        onClick={() => expandable && setOpen(!open)}
        aria-expanded={expandable ? open : undefined}
        disabled={!expandable}
      >
        <span className={styles.icon}>
          <StatusIcon status={activity.status} />
        </span>
        <span className={styles.title}>{activity.title}</span>
        {activity.detail ? <span className={styles.detail}>{activity.detail}</span> : null}
        <span className="visually-hidden">{STATUS_LABEL[activity.status]}</span>
        {expandable ? (
          <span className={styles.chevron} data-open={open}>
            <ChevronRightIcon size={13} />
          </span>
        ) : null}
      </button>
      {open && activity.diff ? <DiffView diff={activity.diff} maxHeight={320} /> : null}
    </li>
  );
}

export function ActivityList({ activity }: { activity: ToolActivity[] }) {
  if (activity.length === 0) return null;
  const reviews = activity.filter((a) => a.status === 'awaiting_approval');
  return (
    <div className={styles.activity}>
      <ul className={styles.list} aria-label="Agent activity">
        {activity.map((a) => (
          <ActivityRow key={a.id} activity={a} />
        ))}
      </ul>
      {reviews.map((a) => (
        <ReviewCard key={`review-${a.id}`} activity={a} />
      ))}
    </div>
  );
}

