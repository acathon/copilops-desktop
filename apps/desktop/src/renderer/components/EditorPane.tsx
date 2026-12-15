// On-demand code editor (CodeMirror 6) for one project file. Saving goes through
// the runtime, which checks the path and that the file did not change since it
// was opened. An approved agent edit reloads the file when there are no unsaved
// changes.
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json } from '@codemirror/lang-json';
import { markdown } from '@codemirror/lang-markdown';
import { python } from '@codemirror/lang-python';
import { rust } from '@codemirror/lang-rust';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { Annotation, EditorState, type Extension } from '@codemirror/state';
import { keymap } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import { basicSetup, EditorView } from 'codemirror';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useAppState, useStore } from '../state/store';
import { CloseIcon } from './icons';
import styles from './EditorPane.module.css';

/** Marks document changes made by loading a file, as opposed to the user's edits. */
const loaded = Annotation.define<boolean>();

/** Unsaved text by file, kept when the editor closes or shows another file. */
const unsaved = new Map<string, { text: string; sha: string | null }>();

/**
 * The element CodeMirror mounts in. It lives in a shadow root because there
 * CodeMirror uses constructable stylesheets; in the document it would inject
 * <style> elements, which the renderer's CSP blocks.
 */
function mountPoint(host: HTMLElement): { root: ShadowRoot; parent: HTMLElement } {
  const root = host.shadowRoot ?? host.attachShadow({ mode: 'open' });
  const parent = document.createElement('div');
  parent.style.height = '100%';
  root.replaceChildren(parent);
  return { root, parent };
}

function languageFor(path: string): Extension[] {
  const ext = path.split('.').pop()?.toLowerCase() ?? '';
  if (['ts', 'tsx', 'mts', 'cts'].includes(ext)) return [javascript({ typescript: true, jsx: ext.endsWith('x') })];
  if (['js', 'jsx', 'mjs', 'cjs'].includes(ext)) return [javascript({ jsx: ext.endsWith('x') })];
  if (ext === 'rs') return [rust()];
  if (ext === 'py') return [python()];
  if (ext === 'json' || ext === 'jsonc') return [json()];
  if (ext === 'md' || ext === 'mdx') return [markdown()];
  if (['css', 'scss', 'less'].includes(ext)) return [css()];
  if (['html', 'htm', 'xml', 'svg'].includes(ext)) return [html()];
  return [];
}

// Colours come from the design tokens, so the editor follows the app theme.
const highlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.controlKeyword, tags.modifier], color: 'var(--syntax-keyword)' },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: 'var(--syntax-string)' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--syntax-comment)', fontStyle: 'italic' },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: 'var(--syntax-number)' },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: 'var(--syntax-function)' },
  { tag: [tags.typeName, tags.className, tags.namespace], color: 'var(--syntax-type)' },
  { tag: [tags.propertyName, tags.attributeName], color: 'var(--syntax-property)' },
  { tag: [tags.heading], color: 'var(--syntax-keyword)', fontWeight: '600' },
  { tag: [tags.link, tags.url], color: 'var(--syntax-string)', textDecoration: 'underline' },
]);

const editorTheme = EditorView.theme({
  '&': { height: '100%', backgroundColor: 'var(--surface-app)', color: 'var(--text-primary)', fontSize: '13px' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.55' },
  '.cm-gutters': { backgroundColor: 'var(--surface-app)', color: 'var(--text-muted)', border: 'none' },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--surface-hover)' },
  '.cm-cursor': { borderLeftColor: 'var(--text-primary)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': { backgroundColor: 'var(--accent-soft)' },
  '.cm-panels': { backgroundColor: 'var(--surface-elevated)', color: 'var(--text-primary)' },
});

export function EditorPane({ projectId, path }: { projectId: string; path: string }) {
  const store = useStore();
  const { filesVersion } = useAppState();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const sha = useRef<string | null>(null);
  const dirtyRef = useRef(false);
  const [dirty, setDirty] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [conflict, setConflict] = useState(false);
  const version = filesVersion[projectId] ?? 0;
  const seenVersion = useRef(version);
  const fileKey = `${projectId}:${path}`;

  const save = useCallback(async () => {
    const editor = view.current;
    if (!editor) return;
    setStatus('Saving…');
    const outcome = await store.writeFile(projectId, path, editor.state.doc.toString(), sha.current);
    if (outcome.ok) {
      sha.current = outcome.result.sha256;
      unsaved.delete(fileKey);
      dirtyRef.current = false;
      setDirty(false);
      setConflict(false);
      setStatus('Saved');
    } else {
      setConflict(outcome.error.errorCode === 'file.changed');
      setStatus(outcome.error.message);
    }
  }, [store, projectId, path, fileKey]);

  const saveRef = useRef(save);
  saveRef.current = save;

  const load = useCallback(
    // open: first load. refresh: the file may have changed on disk. reload: the
    // user chose to drop their version. State is checked again after the read,
    // because the user can type (or another load can finish) while it runs.
    async (purpose: 'open' | 'refresh' | 'reload') => {
      const outcome = await store.readFile(projectId, path);
      if (!outcome.ok) {
        setStatus(outcome.error.message);
        return;
      }
      if (purpose === 'open' && view.current) return;
      if (purpose === 'refresh' && (!view.current || dirtyRef.current || outcome.result.sha256 === sha.current)) return;
      // Text left unsaved earlier comes back on first open; an explicit reload drops it.
      const draft = view.current ? undefined : unsaved.get(fileKey);
      sha.current = draft ? draft.sha : outcome.result.sha256;
      const text = draft?.text ?? outcome.result.content;
      const editor = view.current;
      if (editor) {
        unsaved.delete(fileKey);
        editor.dispatch({
          changes: { from: 0, to: editor.state.doc.length, insert: text },
          annotations: loaded.of(true),
        });
      } else if (host.current) {
        view.current = new EditorView({
          ...mountPoint(host.current),
          state: EditorState.create({
            doc: text,
            extensions: [
              basicSetup,
              syntaxHighlighting(highlight),
              editorTheme,
              ...languageFor(path),
              keymap.of([
                {
                  key: 'Mod-s',
                  preventDefault: true,
                  run: () => {
                    void saveRef.current();
                    return true;
                  },
                },
              ]),
              EditorView.updateListener.of((update) => {
                if (update.docChanged && !update.transactions.some((t) => t.annotation(loaded))) {
                  unsaved.set(fileKey, { text: update.state.doc.toString(), sha: sha.current });
                  dirtyRef.current = true;
                  setDirty(true);
                }
              }),
            ],
          }),
        });
      }
      dirtyRef.current = Boolean(draft);
      setDirty(Boolean(draft));
      setConflict(false);
      setStatus(draft ? 'Unsaved changes restored' : null);
    },
    [store, projectId, path, fileKey],
  );

  useEffect(() => {
    void load('open');
    return () => {
      view.current?.destroy();
      view.current = null;
      sha.current = null;
    };
  }, [load]);

  // An approved agent edit or a terminal command changed files: reload if nothing is unsaved.
  // biome-ignore lint/correctness/useExhaustiveDependencies: react to file changes only.
  useEffect(() => {
    if (version === seenVersion.current) return;
    seenVersion.current = version;
    void load('refresh');
  }, [version]);

  return (
    <section className={styles.pane} aria-label={`Editor: ${path}`} data-testid="editor">
      <header className={styles.header}>
        <span className={styles.path} title={path}>
          {path}
        </span>
        {dirty ? (
          <span className={styles.dirty} title="Unsaved changes">
            ● <span className="visually-hidden">Unsaved changes</span>
          </span>
        ) : null}
        <span className={styles.status} role="status">
          {status}
        </span>
        {conflict ? (
          <button type="button" className="btn btn-ghost" onClick={() => void load('reload')}>
            Reload
          </button>
        ) : null}
        <button type="button" className="btn" onClick={() => void save()} disabled={!dirty} data-testid="editor-save">
          Save
        </button>
        <button
          type="button"
          className={styles.close}
          aria-label="Close editor"
          onClick={() => store.openFileInEditor(projectId, null)}
        >
          <CloseIcon size={14} />
        </button>
      </header>
      <div ref={host} className={styles.host} />
    </section>
  );
}
