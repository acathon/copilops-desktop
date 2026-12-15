# UI / UX Specification

## 1. Design direction
A refined hybrid of Claude Desktop and Mistral Vibe:
- Calm, focused, conversational.
- Dark theme by default.
- Restrained surfaces and subtle borders.
- Clear typography and spacing.
- Minimal decorative gradients and glow.
- Dense technical detail only when the user asks to inspect it.

The application should feel like a desktop AI workspace, not an analytics dashboard or an IDE clone.

### 1.1 Interaction references and own identity
Claude Desktop and Mistral Vibe Desktop are the **interaction-quality** references:
- From Claude Desktop: a calm conversation column with a comfortable reading width, a composer pinned to the bottom with model and mode controls, a collapsible sidebar of conversations and projects, a side panel for artifacts and context, smooth token streaming, collapsible tool-activity cards, and minimal window chrome.
- From Mistral Vibe Desktop: several coding sessions/agents running in parallel with a clear status list, local versus sandboxed execution made explicit, and a review-the-diff-then-accept flow.

CopilOps Desktop keeps **its own identity**: its own name, logo, accent colour, iconography and copy. We do not copy another product's logos, illustrations, proprietary fonts, icons, sounds or brand colours, and we do not reproduce their screens pixel for pixel. Typography uses Google Fonts, self-hosted (bundled through Fontsource, OFL-1.1, never fetched at runtime): Inter for the UI and JetBrains Mono for code. An openly licensed serif for long-form reading may be added later.

## 2. Main layout
Three resizable regions:
1. Left navigation sidebar.
2. Center conversation/workspace.
3. Right contextual panel.

The right panel can collapse. The center area receives priority width.

## 3. Sidebar
Compact (default 248 px, 200–360 px, collapsible) and modelled on Claude Desktop / Mistral Vibe density: 32 px rows, 13.5 px labels, 17 px icons from one stroke icon family.

From top to bottom:
1. Window row: sidebar toggle, Back, Forward (Alt+←/→). When the sidebar is collapsed these move into the title bar.
2. **Work | Code** mode switch (segmented control).
3. Navigation: New (Ctrl+N), Search (Ctrl+K), Projects, Library, Agents, Tasks, Integrations, Skills.
4. Pinned projects, Recents (Work chats, or the active project's conversations in Code), Recent projects (Code) with Add project. Sections collapse.
5. Account row (plain text, not a button-looking control): GitHub login and Copilot status, opening a menu with sign-in, Integrations, Diagnostics and the theme; a theme toggle beside it.

Work mode: general conversations without a project (research, documentation, planning). Code mode: project-aware conversations; open projects appear as tabs in the title bar and the active project is shown by its tab, not a banner.

### 3.1 Home screen
Shown for a new conversation in either mode: the CopilOps mark and a time-of-day greeting with the GitHub login, centred slightly above the middle; a large composer (text, "+" menu with Attach project files and Add project folder, send); below it the project picker (left) and the model and execution-mode pickers (right); then three quiet suggestions that fill the composer. When Copilot is not connected or its CLI is missing, a slim connection strip sits under the composer's top edge (no central sign-in card).

### 3.2 Pages
Projects (list, pin, add), Library (all conversations, All / Work / Code filter, title filter), Agents (available agents and their state, activity summary), Tasks (work in progress with Stop), Integrations (GitHub Copilot status, models, MCP servers), Skills. Pages show real runtime state only; where a capability does not exist yet the page says so plainly.

### 3.3 Project panel and editor (Code mode)
The right panel holds Files (lazy tree, `.gitignore` respected), Changes (branch, staged and unstaged files, diff), Terminal (the user's commands, output, exit code, Stop) and Project (instructions for the agent, repository instruction files). Opening a file splits the workspace into conversation and editor; Ctrl+S saves, unsaved text survives closing the editor within the session, and an approved agent edit reloads an unmodified file.

Agent activity appears inside the reply as one quiet line per tool call. A proposed change shows as a card with its diff and Approve / Reject; the same card appears on the Tasks page.

## 4. Conversation workspace
Required:
- Streaming assistant output.
- Markdown and code rendering.
- Copy actions.
- Attachments.
- Tool activity summaries.
- Agent activity summaries.
- Execution progress.
- Approval cards.
- Error and cancellation states.
- Composer with session mode indicator.
- Keyboard shortcuts.

Do not flood the transcript with raw logs. Show concise summaries with expandable details.

## 5. Contextual panel
Show relevant context only:
- Project and task.
- Active agent and delegation tree.
- Execution status.
- Files touched.
- Diff/test summary.
- Pending approvals.
- Current policy indicators.

## 6. Agent Dashboard
Dedicated page with:
- Global counts by state.
- Agent list and filters.
- Parent/child hierarchy.
- Current task and project label.
- Model and runtime.
- Execution duration.
- Resource data when available.
- Logs and event timeline.
- Errors and approval queue.

Never expose one project's private context in another project's view.

## 7. Optional coding workspace
Open on demand. May contain:
- File tree.
- Monaco or another embeddable editor.
- Terminal.
- Git diff.
- Test output.
- Execution panel.

Do not recreate the complete VS Code Workbench. Keep the coding surface consistent with the rest of the product.

## 8. Visual tokens
Tokens are CSS custom properties defined once (`packages/ui/tokens.css` or the renderer's `styles/tokens.css`), with dark as the default theme and light as an alternate set. Components consume only semantic tokens. Define semantic tokens rather than scattering raw colors:
- `--surface-app`
- `--surface-sidebar`
- `--surface-panel`
- `--surface-elevated`
- `--text-primary`
- `--text-secondary`
- `--text-muted`
- `--border-subtle`
- `--accent`
- `--status-success`
- `--status-warning`
- `--status-danger`
- `--focus-ring`

Use accessible contrast. Status must not be communicated by color alone.

## 9. Interaction requirements
- Resizable/collapsible panels.
- Project switching without losing unsaved UI state.
- Command palette.
- Keyboard navigation.
- Context menus.
- Confirmation dialogs for destructive actions.
- Toast notifications for transient outcomes.
- Persistent error surfaces for unresolved failures.
- Loading, empty, offline, and reconnecting states.

## 10. Prototype acceptance
Before backend-heavy implementation, build a navigable UI prototype with representative data for:
- Conversation.
- Project view.
- Agent Dashboard.
- Task board.
- Approval flow.
- Integration settings.
- Optional coding workspace.

Label mock data clearly. Do not imply that mocked actions are real execution.

## 11. Window chrome (Electron, Windows-first)
- Frameless window with a custom title bar drawn by the renderer and native caption buttons through Electron's Windows title-bar overlay, so snap layouts and accessibility of the caption buttons are preserved.
- The draggable region excludes all interactive controls.
- Windows 11 backdrop material (Mica) is optional and must degrade to the solid `--surface-app` colour; verify Electron support for the pinned version in Phase 1.
- Tray icon with status (idle / agents running / approval waiting) and a quick "open approvals" action.
- Native notifications for approvals and finished executions, respecting Focus Assist.

## 12. Frontend implementation
- React 19 + TypeScript + Vite; strict TypeScript; function components and hooks.
- Accessible behaviour from Radix UI primitives (dialogs, menus, popovers, tabs, tooltips), styled with our tokens via CSS Modules. No global UI framework theme to fight.
- State: server state comes only from the runtime protocol (a small typed client with request caching and event-driven invalidation); UI-only state (panel sizes, open tabs, drafts) per project in a lightweight store and persisted through the runtime `settings` commands, never `localStorage` for anything sensitive.
- Streaming text rendering is incremental and batched per animation frame to keep input latency low.
- Markdown with raw HTML disabled; code highlighting on the main thread only for short blocks, otherwise in a Web Worker.
- Keyboard-first: command palette (Ctrl+K), Ctrl+N new conversation, Ctrl+Tab project switching, focus rings from `--focus-ring`, and full screen-reader labels.
- Storybook-style component catalogue is deferred; a hidden in-app "UI gallery" route renders all components with representative data, clearly marked as sample data.
