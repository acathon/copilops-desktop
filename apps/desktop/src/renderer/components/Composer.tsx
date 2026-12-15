// Floating message composer: auto-growing text field, model picker and a round
// send / stop button. Enter sends, Shift+Enter adds a line.
import type { ModelInfo } from '@copilops/protocol';
import { type FormEvent, type KeyboardEvent, useId } from 'react';
import { ArrowUpIcon, StopIcon } from './icons';
import styles from './Composer.module.css';

export interface ComposerProps {
  value: string;
  onChange: (value: string) => void;
  onSend: () => void;
  onStop: () => void;
  busy: boolean;
  disabled: boolean;
  models: ModelInfo[];
  model: string;
  onModelChange: (model: string) => void;
  placeholder: string;
  autoFocus?: boolean;
}

export function Composer(props: ComposerProps) {
  const inputId = useId();
  const modelId = useId();
  const canSend = !props.disabled && !props.busy && props.value.trim().length > 0;
  const options = props.models.some((m) => m.id === props.model)
    ? props.models
    : [{ id: props.model, name: props.model }, ...props.models];

  const submit = (event?: FormEvent) => {
    event?.preventDefault();
    if (canSend) props.onSend();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      submit();
    }
  };

  return (
    <div className={styles.wrap}>
      <form className={styles.composer} onSubmit={submit} data-testid="composer">
        <label htmlFor={inputId} className="visually-hidden">
          Message
        </label>
        <textarea
          id={inputId}
          className={styles.input}
          rows={1}
          value={props.value}
          placeholder={props.placeholder}
          onChange={(event) => props.onChange(event.target.value)}
          onKeyDown={onKeyDown}
          // biome-ignore lint/a11y/noAutofocus: the composer is the primary control of an empty conversation.
          autoFocus={props.autoFocus}
          data-testid="composer-input"
        />
        <div className={styles.toolbar}>
          <label htmlFor={modelId} className="visually-hidden">
            Model
          </label>
          <select
            id={modelId}
            className={styles.model}
            value={props.model}
            onChange={(event) => props.onModelChange(event.target.value)}
            data-testid="model-select"
          >
            {options.map((model) => (
              <option key={model.id} value={model.id}>
                {model.name}
              </option>
            ))}
          </select>
          {props.busy ? (
            <button type="button" className={`${styles.round} ${styles.stop}`} aria-label="Stop response" onClick={props.onStop}>
              <StopIcon />
            </button>
          ) : (
            <button
              type="submit"
              className={styles.round}
              aria-label="Send message"
              aria-disabled={canSend ? undefined : 'true'}
            >
              <ArrowUpIcon />
            </button>
          )}
        </div>
      </form>
      <p className={styles.disclaimer}>Copilot can make mistakes. Review answers before you rely on them.</p>
    </div>
  );
}
