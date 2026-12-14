# Milestone screenshots

Captured automatically from the real built app by the Playwright end-to-end suite
(`pnpm screenshots` on a milestone branch writes to `docs/screenshots/<milestone>/`).
Test project folders are created under `C:\Users\Public\copilops-e2e` so no personal
path appears in the images.

## Phase 1 — Desktop foundation (`phase-1-desktop-foundation/`)

| Screenshot | Shows |
|---|---|
| `01-welcome.png` | First launch: runtime connected, empty project list, upcoming areas labelled by phase |
| `02-add-project-dialog.png` | Native modal dialog for adding a project folder |
| `03-project-workspace.png` | Two open project tabs, project workspace, context panel with project and runtime details |
| `04-context-panel-collapsed.png` | Workspace with the context panel collapsed |
| `05-runtime-reconnecting.png` | Runtime process killed: reconnecting banner and status, then automatic recovery |
