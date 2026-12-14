// First-run onboarding: two clear steps (connect GitHub Copilot, add a project).
import type { CopilotStatus } from '@copilops/protocol';
import { CheckIcon, FolderPlusIcon, GitHubIcon, LogoMark } from './icons';
import styles from './Welcome.module.css';

export interface WelcomeProps {
  hasProjects: boolean;
  copilot: CopilotStatus | null;
  signingIn: boolean;
  connected: boolean;
  onSignIn: () => void;
  onAddProject: () => void;
}

export function Welcome({ hasProjects, copilot, signingIn, connected, onSignIn, onAddProject }: WelcomeProps) {
  const signedIn = Boolean(copilot?.signed_in);
  const cliMissing = copilot !== null && !copilot.cli_available;

  return (
    <div className={styles.welcome}>
      <LogoMark size={48} />
      <h1 className={styles.title}>Welcome to CopilOps Desktop</h1>
      <p className={styles.lead}>Your workspace for building software with GitHub Copilot agents.</p>

      <ol className={styles.steps}>
        <li className={styles.step} data-done={signedIn}>
          <span className={styles.stepIcon} aria-hidden="true">
            {signedIn ? <CheckIcon /> : <GitHubIcon />}
          </span>
          <div className={styles.stepText}>
            <h2>Connect GitHub Copilot</h2>
            <p>
              {signedIn
                ? `Signed in as ${copilot?.login ?? 'your GitHub account'}.`
                : cliMissing
                  ? (copilot?.message ?? 'Install the GitHub Copilot CLI to continue.')
                  : 'Sign in once with your GitHub account. CopilOps keeps this sign-in separate from your terminal.'}
            </p>
          </div>
          {signedIn ? (
            <span className={styles.done}>Connected</span>
          ) : cliMissing ? null : (
            <button
              type="button"
              className="btn btn-primary"
              aria-disabled={signingIn || !connected ? 'true' : undefined}
              onClick={() => {
                if (!signingIn && connected) onSignIn();
              }}
            >
              {signingIn ? 'Waiting for browser…' : 'Sign in with GitHub'}
            </button>
          )}
        </li>
        <li className={styles.step}>
          <span className={styles.stepIcon} aria-hidden="true">
            <FolderPlusIcon />
          </span>
          <div className={styles.stepText}>
            <h2>{hasProjects ? 'Open or add a project' : 'Add a project'}</h2>
            <p>
              {hasProjects
                ? 'Pick a project in the sidebar, or register another folder.'
                : 'Choose a folder on your computer. CopilOps registers it; it does not change files.'}
            </p>
          </div>
          <button type="button" className={signedIn ? 'btn btn-primary' : 'btn'} onClick={onAddProject}>
            Add project
          </button>
        </li>
      </ol>
    </div>
  );
}
