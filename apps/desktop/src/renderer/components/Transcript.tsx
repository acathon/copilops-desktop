// Conversation transcript: a centred reading column. User messages sit in soft
// bubbles; assistant replies render as Markdown with a small action row.
import type { Message } from '@copilops/protocol';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { StreamingView } from '../state/store';
import { ActivityList } from './ActivityList';
import { attachmentLabel } from './Composer';
import { CopyButton, Markdown } from './Markdown';
import { FileIcon, PlanIcon, WarningIcon } from './icons';
import styles from './Transcript.module.css';

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });

function AssistantMessage({ message }: { message: Message }) {
  return (
    <article className={styles.assistant} aria-label="Copilot response" data-testid="assistant-message">
      <ActivityList activity={message.activity ?? []} />
      {message.content ? <Markdown text={message.content} /> : null}
      {message.status === 'cancelled' ? <p className={styles.note}>Stopped before completion.</p> : null}
      {message.status === 'failed' ? (
        <p className={styles.error}>
          <WarningIcon />
          {message.error ?? 'Copilot could not answer.'}
        </p>
      ) : null}
      <div className={styles.actions}>
        {message.content ? <CopyButton text={message.content} label="Copy response" /> : null}
        <time dateTime={message.created_at} className={styles.time}>
          {timeFormat.format(new Date(message.created_at))}
        </time>
      </div>
    </article>
  );
}

function UserMessage({ message, projectRoot }: { message: Message; projectRoot: string | null }) {
  const plan = message.execution_mode === 'plan';
  return (
    <div className={styles.userRow}>
      {plan || message.attachments.length > 0 ? (
        <ul className={styles.userMeta} aria-label="Message details">
          {plan ? (
            <li className={styles.badge}>
              <PlanIcon size={13} />
              Plan
            </li>
          ) : null}
          {message.attachments.map((path) => (
            <li key={path} className={styles.badge} title={path}>
              <FileIcon size={12} />
              <span className={styles.badgeMono}>{attachmentLabel(path, projectRoot)}</span>
            </li>
          ))}
        </ul>
      ) : null}
      <p className={styles.userBubble} data-testid="user-message">
        {message.content}
      </p>
    </div>
  );
}

export interface TranscriptProps {
  messages: Message[];
  streaming: StreamingView | null;
  /** The reply in progress answers a Plan-mode message. */
  planning?: boolean;
  projectRoot: string | null;
}

export function Transcript({ messages, streaming, planning = false, projectRoot }: TranscriptProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const stickToBottom = useRef(true);
  const [announcement, setAnnouncement] = useState('');
  const wasStreaming = useRef(Boolean(streaming));

  // Follow new content while the reader is at the bottom; stop following once they scroll up.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && stickToBottom.current) el.scrollTop = el.scrollHeight;
  }, [messages, streaming?.content, streaming?.activity]);

  // Announce completion once (not every streamed token) to assistive technology.
  useEffect(() => {
    if (wasStreaming.current && !streaming) setAnnouncement('Copilot finished responding.');
    wasStreaming.current = Boolean(streaming);
  }, [streaming]);

  return (
    <div
      ref={scroller}
      className={styles.scroller}
      onScroll={(event) => {
        const el = event.currentTarget;
        stickToBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
      }}
    >
      <div className={styles.column} role="log" aria-busy={streaming ? true : undefined} data-testid="transcript">
        {messages.map((message) =>
          message.role === 'user' ? (
            <UserMessage key={message.id} message={message} projectRoot={projectRoot} />
          ) : (
            <AssistantMessage key={message.id} message={message} />
          ),
        )}
        {streaming ? (
          <article className={styles.assistant} aria-label="Copilot is responding" data-testid="streaming-message">
            <ActivityList activity={streaming.activity} />
            {streaming.content ? (
              <Markdown text={streaming.content} />
            ) : streaming.activity.some((a) => a.status === 'awaiting_approval') ? null : (
              <p className={styles.thinking}>
                <span className={styles.pulse} aria-hidden="true" />
                {planning ? 'Planning…' : 'Thinking…'}
              </p>
            )}
          </article>
        ) : null}
      </div>
      <p className="visually-hidden" role="status">
        {announcement}
      </p>
    </div>
  );
}
