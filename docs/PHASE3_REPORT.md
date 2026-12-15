# Phase 3 report — Projects and coding workspace

Date: 2026-12-15 · Branch: `milestone/phase-3-workspace-shell` · Release: v0.3.0

## Exit criterion
"User can complete a basic repository-aware coding task with reviewable changes."

**Met**, with the fake agent through the whole app (end-to-end test) and with real GitHub Copilot through the runtime (opt-in live test). In the live run Copilot listed and searched the project, read the file, proposed an edit, waited for the approval, and the file was fixed. Asked to read a file outside the project it was refused; asked to run a command it had no tool for it.

## Delivered
- Work and Code modes, navigation pages, search, history, pinned projects (ADR-018).
- Agent tools with approvals, activity in the conversation and an audit trail (ADR-019).
- Git status and diff, file tree, on-demand editor (ADR-020), terminal, project instructions.

## Verification
| Check | Result |
|---|---|
| Rust tests | 44 passed (plus the 2 opt-in live tests below); clippy with warnings denied clean |
| TypeScript | typecheck clean; 41 unit tests passed |
| End-to-end (built app, real runtime, fake agent) | 5 passed |
| Live Copilot | conversation and reviewed coding task passed |

## Defects found on the way
- The Copilot signature check failed when CopilOps was started from PowerShell 7 (inherited `PSModulePath`). It failed closed. Windows PowerShell is now started by absolute path without that variable.
- The editor first rendered unstyled because the CSP blocked its injected styles; the functional test passed and only the screenshot showed it. The test now checks the styling.
- Reopening a file could overwrite restored unsaved text when two loads finished out of order (found as an intermittent end-to-end failure). Each load now has a purpose and re-checks the editor state after reading; the scenario passed 10 of 10 repeated runs.

## Limitations
- No sandbox yet: agents cannot run commands, tests or builds.
- Secret files are recognized by name only.
- The terminal is command by command (no interactive programs).
- Files are limited to 512 KB for reading and 1 MB for writing, UTF-8 text only.
- Unsaved editor text is lost when the app closes.
