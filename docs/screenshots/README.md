# Milestone screenshots

Captured automatically from the real built app by the Playwright end-to-end suite
(`pnpm screenshots` on a milestone branch writes to `docs/screenshots/<milestone>/`).
Test project folders are created under `C:\Users\Public\copilops-e2e` so no personal
path appears in the images.

## Phase 4 — Orchestration (`phase-4-orchestration/`)

The whole end-to-end suite is captured again; new in this phase:

| Screenshot | Shows |
|---|---|
| `18-review-plan.png` | A task plan waiting for approval |
| `19-agents-working.png` | Agent dashboard: the main agent and the two agents it delegated to |
| `20-task-board.png` | Task board with a task waiting for its prerequisites |
| `21-task-details.png` | Task details: criteria, prerequisites, report |
| `22-new-task.png` | Creating a task by hand |

## Phase 3 — Workspace shell (`phase-3-workspace-shell/`)

| Screenshot | Shows |
|---|---|
| `01-work-home.png` | First launch in Work mode: sidebar, greeting, composer with project / model / mode pickers, suggestions |
| `02-work-conversation.png` | A Work conversation (no project) streamed in and listed under Recents |
| `03-add-project-dialog.png` | Adding a project from the Projects page |
| `04-code-home.png` | Code mode home for the new project tab |
| `05-code-conversation.png` | Plan-mode message with an attached project file read by the runtime |
| `06-library.png` | Library: every conversation with mode filter |
| `07-search.png` | Ctrl+K search over conversations and projects |
| `08-integrations.png` | Integrations: GitHub Copilot status and models |
| `09-code-conversation-light.png` | Light theme, pinned project, stopped reply |
| `10-project-panel-light.png` | Project panel open (Files) |
| `11-copilot-cli-missing.png` | Copilot CLI missing: connection strip under the composer, send disabled |
| `12-runtime-reconnecting.png` | Runtime killed: reconnecting banner, then automatic recovery |
| `13-review-change.png` | Agent activity and a proposed edit waiting for review |
| `14-git-changes.png` | Git changes and diff |
| `15-editor.png` | On-demand editor beside the conversation |
| `16-terminal.png` | Project terminal |
| `17-project-instructions.png` | Project instructions |

## Phase 1 — Desktop foundation (`phase-1-desktop-foundation/`)

| Screenshot | Shows |
|---|---|
| `01-welcome.png` | First launch: runtime connected, empty project list, upcoming areas labelled by phase |
| `02-add-project-dialog.png` | Native modal dialog for adding a project folder |
| `03-project-workspace.png` | Two open project tabs, project workspace, context panel with project and runtime details |
| `04-context-panel-collapsed.png` | Workspace with the context panel collapsed |
| `05-runtime-reconnecting.png` | Runtime process killed: reconnecting banner and status, then automatic recovery |
