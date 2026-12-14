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

## 2. Main layout
Three resizable regions:
1. Left navigation sidebar.
2. Center conversation/workspace.
3. Right contextual panel.

The right panel can collapse. The center area receives priority width.

## 3. Sidebar
Navigation:
- New conversation
- Conversations
- Projects
- Tasks
- Agents
- Integrations
- Skills
- Settings

Also show recent conversations and open project tabs. Make the active project obvious without using an oversized banner.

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
Define semantic tokens rather than scattering raw colors:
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
