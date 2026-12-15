// Search (Ctrl+K): a native modal <dialog> with a combobox over projects and
// conversations. Arrow keys move the selection, Enter opens it, Esc closes.
import type { Conversation, Project } from '@copilops/protocol';
import { type KeyboardEvent, useEffect, useId, useRef, useState } from 'react';
import { useAppState, useStore } from '../state/store';
import { ChatIcon, CodeIcon, FolderIcon, SearchIcon } from './icons';
import styles from './SearchDialog.module.css';

type Result =
  | { kind: 'project'; id: string; label: string; detail: string; project: Project }
  | { kind: 'conversation'; id: string; label: string; detail: string; conversation: Conversation };

const MAX_RESULTS = 30;

export function SearchDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const store = useStore();
  const state = useAppState();
  const dialog = useRef<HTMLDialogElement>(null);
  const listId = useId();
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);

  useEffect(() => {
    const el = dialog.current;
    if (!el) return;
    if (open && !el.open) {
      setQuery('');
      setActive(0);
      el.showModal();
    } else if (!open && el.open) {
      el.close();
    }
  }, [open]);

  const needle = query.trim().toLowerCase();
  const matches = (text: string) => !needle || text.toLowerCase().includes(needle);
  const projectName = (id: string | null | undefined) => state.projects.find((p) => p.id === id)?.name ?? 'Code';
  const results: Result[] = [
    ...(needle
      ? state.projects
          .filter((p) => matches(p.name) || matches(p.repository_path))
          .map((p): Result => ({ kind: 'project', id: p.id, label: p.name, detail: p.repository_path, project: p }))
      : []),
    ...state.conversationList
      .filter((c) => matches(c.title))
      .map(
        (c): Result => ({
          kind: 'conversation',
          id: c.id,
          label: c.title,
          detail: c.session_type === 'work' ? 'Work' : projectName(c.project_id),
          conversation: c,
        }),
      ),
  ].slice(0, MAX_RESULTS);
  const current = Math.min(active, Math.max(results.length - 1, 0));

  const choose = (result: Result | undefined) => {
    if (!result) return;
    dialog.current?.close();
    if (result.kind === 'project') store.openProject(result.project.id);
    else store.openConversation(result.conversation);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setActive((current + 1) % Math.max(results.length, 1));
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setActive((current - 1 + results.length) % Math.max(results.length, 1));
    } else if (event.key === 'Enter') {
      event.preventDefault();
      choose(results[current]);
    }
  };

  const optionId = (index: number) => `${listId}-option-${index}`;

  return (
    <dialog
      ref={dialog}
      className={styles.dialog}
      aria-label="Search"
      onClose={onClose}
      onClick={(event) => {
        if (event.target === event.currentTarget) dialog.current?.close();
      }}
      data-testid="search-dialog"
    >
      <div className={styles.field}>
        <SearchIcon size={18} />
        <input
          className={styles.input}
          type="text"
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-activedescendant={results.length > 0 ? optionId(current) : undefined}
          aria-autocomplete="list"
          placeholder="Search conversations and projects"
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
          onKeyDown={onKeyDown}
          data-testid="search-input"
        />
        <kbd className={styles.kbd}>Esc</kbd>
      </div>
      <div className={styles.label}>{needle ? 'Results' : 'Recent conversations'}</div>
      <ul id={listId} role="listbox" aria-label="Results" className={styles.results}>
        {results.map((result, index) => (
          <li
            key={`${result.kind}-${result.id}`}
            id={optionId(index)}
            role="option"
            aria-selected={index === current}
            className={styles.result}
            onMouseMove={() => setActive(index)}
            onClick={() => choose(result)}
            data-testid="search-result"
          >
            {result.kind === 'project' ? (
              <FolderIcon size={16} />
            ) : result.conversation.session_type === 'work' ? (
              <ChatIcon size={16} />
            ) : (
              <CodeIcon size={16} />
            )}
            <span className={styles.resultLabel}>{result.label}</span>
            <span className={styles.resultDetail}>{result.detail}</span>
          </li>
        ))}
      </ul>
      {results.length === 0 ? <p className={styles.empty}>{needle ? 'Nothing matches.' : 'No conversations yet.'}</p> : null}
    </dialog>
  );
}
