// "Add project" modal: native <dialog> opened with showModal(), so the browser
// provides focus containment, Esc, an inert page and focus return.
import { type FormEvent, useEffect, useId, useRef, useState } from 'react';
import { useStore } from '../state/store';
import styles from './NewProjectDialog.module.css';

export interface NewProjectDialogProps {
  open: boolean;
  onClose: () => void;
}

type FieldErrors = Partial<Record<'name' | 'repository_path' | 'description', string>>;

function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? '';
}

export function NewProjectDialog({ open, onClose }: NewProjectDialogProps) {
  const store = useStore();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const idempotencyKey = useRef<string>('');
  const [name, setName] = useState('');
  const [folder, setFolder] = useState('');
  const [description, setDescription] = useState('');
  const [errors, setErrors] = useState<FieldErrors>({});
  const [formError, setFormError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const ids = { title: useId(), name: useId(), folder: useId(), folderHint: useId(), description: useId() };

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setName('');
      setFolder('');
      setDescription('');
      setErrors({});
      setFormError(null);
      idempotencyKey.current = crypto.randomUUID();
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  const chooseFolder = async () => {
    const chosen = await store.selectDirectory();
    if (!chosen) return;
    setFolder(chosen);
    setErrors(({ repository_path: _cleared, ...rest }) => rest);
    if (!name.trim()) setName(folderName(chosen));
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const local: FieldErrors = {};
    if (!name.trim()) local.name = 'Enter a name for the project.';
    if (!folder) local.repository_path = 'Choose the project folder.';
    setErrors(local);
    setFormError(null);
    if (Object.keys(local).length > 0) return;

    setBusy(true);
    const trimmed = description.trim();
    const outcome = await store.createProject(
      { name: name.trim(), repository_path: folder, ...(trimmed ? { description: trimmed } : {}) },
      idempotencyKey.current,
    );
    setBusy(false);
    if (outcome.ok) {
      onClose();
      return;
    }
    const fieldErrors: FieldErrors = {};
    for (const f of outcome.error.fields ?? []) {
      if (f.field === 'name' || f.field === 'repository_path' || f.field === 'description') {
        fieldErrors[f.field] = f.message.charAt(0).toUpperCase() + f.message.slice(1) + '.';
      }
    }
    setErrors(fieldErrors);
    if (Object.keys(fieldErrors).length === 0 || outcome.error.errorCode === 'project.repository_in_use') {
      setFormError(outcome.error.message);
    }
    // A validation failure means a later attempt is a new request.
    if (!outcome.error.retryable) idempotencyKey.current = crypto.randomUUID();
  };

  const errorId = (field: keyof FieldErrors) => `${ids[field === 'repository_path' ? 'folder' : field]}-error`;

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={ids.title}
      className={styles.dialog}
      onClose={onClose}
      data-testid="new-project-dialog"
    >
      <form className={styles.form} onSubmit={submit} noValidate>
        <h1 id={ids.title} className={styles.title}>
          Add project
        </h1>

        <div className={styles.field}>
          <label htmlFor={ids.name}>Name</label>
          <input
            id={ids.name}
            value={name}
            maxLength={120}
            autoComplete="off"
            aria-invalid={errors.name ? true : undefined}
            aria-describedby={errors.name ? errorId('name') : undefined}
            onChange={(event) => setName(event.target.value)}
          />
          {errors.name ? (
            <p id={errorId('name')} className={styles.error}>
              {errors.name}
            </p>
          ) : null}
        </div>

        <div className={styles.field}>
          <label htmlFor={ids.folder}>Project folder</label>
          <p id={ids.folderHint} className={styles.hint}>
            CopilOps registers the folder. It does not change any files.
          </p>
          <div className={styles.folderRow}>
            <input
              id={ids.folder}
              value={folder}
              readOnly
              placeholder="No folder chosen"
              aria-invalid={errors.repository_path ? true : undefined}
              aria-describedby={[ids.folderHint, errors.repository_path ? errorId('repository_path') : '']
                .filter(Boolean)
                .join(' ')}
              className={styles.mono}
            />
            <button type="button" className="btn" onClick={() => void chooseFolder()}>
              Choose folder…
            </button>
          </div>
          {errors.repository_path ? (
            <p id={errorId('repository_path')} className={styles.error}>
              {errors.repository_path}
            </p>
          ) : null}
        </div>

        <div className={styles.field}>
          <label htmlFor={ids.description}>Description (optional)</label>
          <textarea
            id={ids.description}
            value={description}
            rows={2}
            maxLength={2000}
            aria-invalid={errors.description ? true : undefined}
            aria-describedby={errors.description ? errorId('description') : undefined}
            onChange={(event) => setDescription(event.target.value)}
          />
          {errors.description ? (
            <p id={errorId('description')} className={styles.error}>
              {errors.description}
            </p>
          ) : null}
        </div>

        {formError ? (
          <p role="alert" className={styles.formError}>
            {formError}
          </p>
        ) : null}

        <div className={styles.actions}>
          <button type="button" className="btn" onClick={() => dialogRef.current?.close()}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" aria-disabled={busy ? 'true' : undefined}>
            {busy ? 'Adding…' : 'Add project'}
          </button>
        </div>
      </form>
    </dialog>
  );
}
