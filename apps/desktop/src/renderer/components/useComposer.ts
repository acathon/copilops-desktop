// Composer state for one context (a conversation, or the home screen of a mode
// or project): draft text that survives switching away, the chosen model and
// execution mode, attached files, and sending.
import type { ExecutionMode } from '@copilops/protocol';
import { useRef, useState } from 'react';
import { MAX_SELECTED_FILES } from '../../shared/bridge';
import { drafts, useAppState, useStore } from '../state/store';

// The last choices carry over to new conversations.
let lastExecutionMode: ExecutionMode = 'ask';
let lastModel: string | null = null;

export function useComposer(contextKey: string, conversationModel: string | null) {
  const store = useStore();
  const { copilot } = useAppState();
  const [value, setValueState] = useState(() => drafts.get(contextKey) ?? '');
  const [model, setModelState] = useState(() => conversationModel ?? lastModel ?? copilot?.default_model ?? 'auto');
  const [executionMode, setModeState] = useState<ExecutionMode>(lastExecutionMode);
  const [attachments, setAttachments] = useState<string[]>([]);
  const [sending, setSending] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const setValue = (next: string) => {
    if (next) drafts.set(contextKey, next);
    else drafts.delete(contextKey);
    setValueState(next);
  };

  return {
    value,
    setValue,
    model,
    setModel: (next: string) => {
      lastModel = next;
      setModelState(next);
    },
    executionMode,
    setExecutionMode: (next: ExecutionMode) => {
      lastExecutionMode = next;
      setModeState(next);
    },
    attachments,
    addAttachments: (paths: string[]) =>
      setAttachments((current) => [...new Set([...current, ...paths])].slice(0, MAX_SELECTED_FILES)),
    removeAttachment: (path: string) => setAttachments((current) => current.filter((p) => p !== path)),
    sending,
    inputRef,
    focus: () => inputRef.current?.focus(),
    async send(): Promise<void> {
      const content = value.trim();
      if (!content || sending) return;
      setSending(true);
      const result = await store.sendMessage({ content, model, executionMode, attachments });
      setSending(false);
      if (result.ok) {
        setValueState('');
        setAttachments([]);
      }
    },
  };
}

export type ComposerState = ReturnType<typeof useComposer>;
