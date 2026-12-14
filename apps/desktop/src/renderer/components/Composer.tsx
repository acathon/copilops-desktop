// Message composer. "hero" (home screen): a roomy field with the project, model
// and mode pickers below it. "docked" (conversation): compact, pickers inside.
// Enter sends, Shift+Enter adds a line.
import type { ExecutionMode, ModelInfo } from '@copilops/protocol';
import { type FormEvent, type KeyboardEvent, type ReactNode, useId } from 'react';
import { ArrowUpIcon, ChatIcon, ChevronDownIcon, CloseIcon, FileIcon, PlanIcon, PlusIcon, StopIcon } from './icons';
import { Menu, type MenuItem } from './Menu';
import type { ComposerState } from './useComposer';
import styles from './Composer.module.css';

export const EXECUTION_MODES: Record<ExecutionMode, { label: string; description: string; icon: ReactNode }> = {
  ask: { label: 'Ask', description: 'Answer the request directly', icon: <ChatIcon size={15} /> },
  plan: { label: 'Plan', description: 'Outline a plan before any change', icon: <PlanIcon size={15} /> },
};

/** Shows a project file relative to its project folder. */
export function attachmentLabel(path: string, projectRoot: string | null): string {
  const normalized = path.replaceAll('\\', '/');
  const root = projectRoot?.replaceAll('\\', '/').replace(/\/+$/, '');
  if (root && normalized.toLowerCase().startsWith(`${root.toLowerCase()}/`)) return normalized.slice(root.length + 1);
  return normalized.split('/').pop() ?? path;
}

export interface ComposerProps {
  variant: 'hero' | 'docked';
  composer: ComposerState;
  /** A reply is streaming in this conversation. */
  busy: boolean;
  onStop: () => void;
  /** Sending is possible (runtime connected, Copilot signed in, a project in Code mode). */
  canSend: boolean;
  placeholder: string;
  models: ModelInfo[];
  projectRoot: string | null;
  addItems: MenuItem[];
  footerStart?: ReactNode;
  error: string | null;
  autoFocus?: boolean;
}

function modelName(id: string, models: ModelInfo[]): string {
  if (id === 'auto') return 'Auto';
  return models.find((m) => m.id === id)?.name ?? id;
}

export function Composer(props: ComposerProps) {
  const { composer } = props;
  const inputId = useId();
  const ready = props.canSend && !props.busy && !composer.sending && composer.value.trim().length > 0;
  const models = props.models.some((m) => m.id === composer.model)
    ? props.models
    : [{ id: composer.model, name: modelName(composer.model, props.models) }, ...props.models];

  const submit = (event?: FormEvent) => {
    event?.preventDefault();
    if (ready) void composer.send();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      submit();
    }
  };

  const modelMenu = (
    <Menu
      label="Model"
      triggerClassName={styles.picker}
      placement={props.variant === 'docked' ? 'above' : 'below'}
      align="end"
      testId="model-menu"
      trigger={
        <>
          <span className={styles.pickerLabel}>{modelName(composer.model, props.models)}</span>
          <ChevronDownIcon size={13} />
        </>
      }
      sections={[
        {
          label: 'Model',
          items: models.map((m) => ({
            key: m.id,
            label: modelName(m.id, props.models),
            checked: m.id === composer.model,
            onSelect: () => composer.setModel(m.id),
            testId: `model-${m.id}`,
          })),
        },
      ]}
    />
  );
  const mode = EXECUTION_MODES[composer.executionMode];
  const modeMenu = (
    <Menu
      label="Execution mode"
      triggerClassName={styles.picker}
      placement={props.variant === 'docked' ? 'above' : 'below'}
      align="end"
      testId="mode-menu"
      trigger={
        <>
          {mode.icon}
          <span className={styles.pickerLabel}>{mode.label}</span>
          <ChevronDownIcon size={13} />
        </>
      }
      sections={[
        {
          label: 'Mode',
          items: (Object.keys(EXECUTION_MODES) as ExecutionMode[]).map((key) => ({
            key,
            label: EXECUTION_MODES[key].label,
            description: EXECUTION_MODES[key].description,
            icon: EXECUTION_MODES[key].icon,
            checked: key === composer.executionMode,
            onSelect: () => composer.setExecutionMode(key),
            testId: `execution-${key}`,
          })),
        },
      ]}
    />
  );

  return (
    <div className={styles.wrap} data-variant={props.variant}>
      <form className={styles.composer} onSubmit={submit} data-testid="composer">
        {composer.attachments.length > 0 ? (
          <ul className={styles.chips} aria-label="Attached files">
            {composer.attachments.map((path) => {
              const label = attachmentLabel(path, props.projectRoot);
              return (
                <li key={path} className={styles.chip} title={path} data-testid="attachment-chip">
                  <FileIcon size={13} />
                  <span className={styles.chipLabel}>{label}</span>
                  <button type="button" aria-label={`Remove ${label}`} onClick={() => composer.removeAttachment(path)}>
                    <CloseIcon size={12} />
                  </button>
                </li>
              );
            })}
          </ul>
        ) : null}
        <label htmlFor={inputId} className="visually-hidden">
          Message
        </label>
        <textarea
          ref={composer.inputRef}
          id={inputId}
          className={styles.input}
          rows={1}
          value={composer.value}
          placeholder={props.placeholder}
          onChange={(event) => composer.setValue(event.target.value)}
          onKeyDown={onKeyDown}
          // biome-ignore lint/a11y/noAutofocus: the composer is the primary control of the screen.
          autoFocus={props.autoFocus}
          data-testid="composer-input"
        />
        <div className={styles.toolbar}>
          <Menu
            label="Add to message"
            iconOnly
            triggerClassName={styles.tool}
            placement={props.variant === 'docked' ? 'above' : 'below'}
            testId="composer-add"
            trigger={<PlusIcon size={18} />}
            sections={[{ items: props.addItems }]}
          />
          <span className={styles.spacer} />
          {props.variant === 'docked' ? (
            <>
              {modeMenu}
              {modelMenu}
            </>
          ) : null}
          {props.busy ? (
            <button type="button" className={`${styles.send} ${styles.stop}`} aria-label="Stop response" onClick={props.onStop}>
              <StopIcon />
            </button>
          ) : (
            <button type="submit" className={styles.send} aria-label="Send message" aria-disabled={ready ? undefined : 'true'}>
              <ArrowUpIcon size={17} />
            </button>
          )}
        </div>
      </form>
      {props.error ? (
        <p className={styles.error} role="alert">
          {props.error}
        </p>
      ) : null}
      {props.variant === 'hero' ? (
        <div className={styles.below}>
          {props.footerStart}
          <span className={styles.spacer} />
          {modelMenu}
          {modeMenu}
        </div>
      ) : (
        <p className={styles.disclaimer}>Copilot can make mistakes. Review answers before you rely on them.</p>
      )}
    </div>
  );
}
