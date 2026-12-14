// One project's workspace (a tab panel). Panels of open projects stay mounted and
// are only hidden, so drafts and scroll positions survive tab switches.
import type { CopilotStatus, Project } from '@copilops/protocol';
import { useState } from 'react';
import { useAppState, useStore } from '../state/store';
import { Composer } from './Composer';
import { GitHubIcon } from './icons';
import { tabId } from './ProjectTabs';
import { Transcript } from './Transcript';
import styles from './ProjectWorkspace.module.css';

function SignInPanel({ copilot, signingIn }: { copilot: CopilotStatus; signingIn: boolean }) {
  const store = useStore();
  return (
    <div className={styles.center}>
      <section className={styles.card} aria-labelledby="copilot-sign-in-title" data-testid="copilot-sign-in">
        <span className={styles.cardIcon}>
          <GitHubIcon />
        </span>
        <h1 id="copilot-sign-in-title" className={styles.cardTitle}>
          {copilot.cli_available ? 'Connect GitHub Copilot' : 'GitHub Copilot CLI needed'}
        </h1>
        <p className={styles.cardText}>{copilot.message}</p>
        {copilot.cli_available ? (
          <button
            type="button"
            className="btn btn-primary btn-lg"
            aria-disabled={signingIn ? 'true' : undefined}
            onClick={() => {
              if (!signingIn) void store.signIn();
            }}
          >
            {signingIn ? 'Waiting for browser sign-in…' : 'Sign in with GitHub'}
          </button>
        ) : null}
        <button type="button" className="btn btn-ghost" onClick={() => void store.refreshCopilot(true)}>
          Check again
        </button>
        <p className={styles.cardHint}>
          The Copilot CLI opens your browser and stores its token in Windows Credential Manager. CopilOps keeps a
          sign-in separate from your terminal, so your personal Copilot settings and MCP servers do not apply here.
        </p>
      </section>
    </div>
  );
}

export interface ProjectWorkspaceProps {
  project: Project;
  selected: boolean;
}

export function ProjectWorkspace({ project, selected }: ProjectWorkspaceProps) {
  const store = useStore();
  const state = useAppState();
  const [draft, setDraft] = useState('');
  const [chosenModel, setChosenModel] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const conversationId = state.activeConversationByProject[project.id] ?? null;
  const conversation = conversationId
    ? (state.conversationsByProject[project.id] ?? []).find((c) => c.id === conversationId)
    : undefined;
  const view = conversationId ? state.conversations[conversationId] : undefined;
  const copilot = state.copilot;
  const ready = Boolean(copilot?.cli_available && copilot.signed_in);
  const busy = Boolean(view?.streaming);
  const model = chosenModel ?? conversation?.model ?? copilot?.default_model ?? 'auto';
  const hasContent = Boolean(view && (view.messages.length > 0 || view.streaming));

  const send = async () => {
    const text = draft.trim();
    if (!text) return;
    setError(null);
    setDraft('');
    const outcome = await store.sendMessage(project.id, text, model);
    if (!outcome.ok) {
      setDraft(text);
      setError(outcome.error.message);
    }
  };

  const composer = (
    <Composer
      value={draft}
      onChange={setDraft}
      onSend={() => void send()}
      onStop={() => {
        if (conversationId) void store.cancelTurn(conversationId);
      }}
      busy={busy}
      disabled={!ready || state.runtime.state !== 'connected'}
      models={copilot?.models ?? []}
      model={model}
      onModelChange={setChosenModel}
      placeholder={`Ask Copilot about ${project.name}…`}
      autoFocus={selected && !hasContent}
    />
  );

  return (
    <section
      role="tabpanel"
      aria-labelledby={tabId(project.id)}
      hidden={!selected}
      className={styles.panel}
      data-testid={`workspace-${project.id}`}
    >
      {copilot && !ready ? (
        <SignInPanel copilot={copilot} signingIn={state.signingIn} />
      ) : hasContent && view ? (
        <>
          <Transcript messages={view.messages} streaming={view.streaming} />
          <div className={styles.dock}>
            {error ? (
              <p role="alert" className={styles.error}>
                {error}
              </p>
            ) : null}
            {composer}
          </div>
        </>
      ) : (
        <div className={styles.hero}>
          <h1 className={styles.greeting}>
            What are we working on in <span className={styles.projectName}>{project.name}</span>?
          </h1>
          <p className={styles.subtitle}>
            Ask about the code, plan a change or explore an idea. Copilot can read your question; it cannot run tools
            or change files yet.
          </p>
          {error ? (
            <p role="alert" className={styles.error}>
              {error}
            </p>
          ) : null}
          {composer}
        </div>
      )}
    </section>
  );
}
