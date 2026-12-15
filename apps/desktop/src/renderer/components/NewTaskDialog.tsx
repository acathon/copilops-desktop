// "New task" modal: gives one agent an assignment in a project, now or later.
import { type FormEvent, useEffect, useId, useRef, useState } from 'react';
import { useAppState, useStore } from '../state/store';
import styles from './TasksPage.module.css';

export function NewTaskDialog({ onClose }: { onClose: () => void }) {
  const store = useStore();
  const state = useAppState();
  const dialog = useRef<HTMLDialogElement>(null);
  const id = useId();
  const agents = state.agents.filter((a) => a.enabled && a.id !== 'copilot-chat');
  const [projectId, setProjectId] = useState(state.activeProjectId ?? state.projects[0]?.id ?? '');
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [agentId, setAgentId] = useState(agents[0]?.id ?? '');
  const [criteria, setCriteria] = useState('');
  const [after, setAfter] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => dialog.current?.showModal(), []);
  const candidates = state.tasks.filter((t) => t.project_id === projectId && t.status !== 'cancelled').slice(0, 20);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const submitter = (event.nativeEvent as SubmitEvent).submitter as HTMLButtonElement | null;
    setBusy(true);
    const outcome = await store.createTask({
      project_id: projectId,
      title,
      description,
      agent_id: agentId,
      acceptance_criteria: criteria
        .split('\n')
        .map((c) => c.trim())
        .filter(Boolean),
      depends_on: after,
      start: submitter?.value === 'start',
    });
    setBusy(false);
    if (outcome.ok) {
      dialog.current?.close();
      return;
    }
    const field = outcome.error.fields?.[0];
    setError(field ? `${field.field}: ${field.message}` : outcome.error.message);
  };

  return (
    <dialog ref={dialog} className={styles.dialog} aria-labelledby={`${id}-heading`} onClose={onClose} data-testid="new-task-dialog">
      <form onSubmit={(event) => void submit(event)} className={styles.form}>
        <h2 id={`${id}-heading`}>New task</h2>
        <label htmlFor={`${id}-title`}>Title</label>
        <input id={`${id}-title`} value={title} maxLength={200} required onChange={(e) => setTitle(e.target.value)} />
        <div className={styles.pair}>
          <div>
            <label htmlFor={`${id}-project`}>Project</label>
            <select
              id={`${id}-project`}
              value={projectId}
              onChange={(e) => {
                setProjectId(e.target.value);
                setAfter([]);
              }}
            >
              {state.projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor={`${id}-agent`}>Agent</label>
            <select id={`${id}-agent`} value={agentId} onChange={(e) => setAgentId(e.target.value)}>
              {agents.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
          </div>
        </div>
        <p className={styles.hint}>{agents.find((a) => a.id === agentId)?.description}</p>
        <label htmlFor={`${id}-text`}>Assignment</label>
        <textarea
          id={`${id}-text`}
          rows={5}
          value={description}
          maxLength={8000}
          placeholder="What should the agent do? It sees the project, not your conversations."
          onChange={(e) => setDescription(e.target.value)}
        />
        <label htmlFor={`${id}-criteria`}>Acceptance criteria (one per line, optional)</label>
        <textarea id={`${id}-criteria`} rows={2} value={criteria} onChange={(e) => setCriteria(e.target.value)} />
        {candidates.length > 0 ? (
          <fieldset className={styles.after}>
            <legend>Start after (optional)</legend>
            {candidates.map((t) => (
              <label key={t.id}>
                <input
                  type="checkbox"
                  checked={after.includes(t.id)}
                  onChange={(e) => setAfter(e.target.checked ? [...after, t.id] : after.filter((x) => x !== t.id))}
                />
                {t.title}
              </label>
            ))}
          </fieldset>
        ) : null}
        {error ? (
          <p role="alert" className={styles.error}>
            {error}
          </p>
        ) : null}
        <footer className={styles.dialogActions}>
          <button type="button" className="btn" onClick={() => dialog.current?.close()}>
            Cancel
          </button>
          <button type="submit" className="btn" value="later" disabled={busy}>
            Save for later
          </button>
          <button type="submit" className="btn btn-primary" value="start" disabled={busy}>
            Start now
          </button>
        </footer>
      </form>
    </dialog>
  );
}
