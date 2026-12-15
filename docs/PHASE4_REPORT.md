# Phase 4 report — Orchestration

Date: 2026-12-15 · Branch: `milestone/phase-4-orchestration` · Release: v0.4.0

## Exit criterion
"Multiple real agent executions are scheduled and observable." **Met 2026-12-15.** In the opt-in live test real Copilot planned two tasks; a code reviewer and a documentation agent worked at the same time; the reviewer found the planted off-by-one bug and the main agent summarized both reports. The dashboard and board show running agents, their parent and their state (end-to-end test with the fake agent).

## Delivered
- Ten agent roles with tool lists enforced by the runtime; plans that need approval; scheduler with limits and dependencies; stop for a whole tree; safe restart (ADR-021).
- Task board, task details, manual tasks, agent dashboard with live tree and history.

## Verification
| Acceptance scenario (AGENT_ORCHESTRATION §10) | Covered by |
|---|---|
| Plan waits for validation and approval | integration, end-to-end, live |
| Two agents run concurrently | integration, end-to-end, live |
| Dependent task waits for prerequisites | integration, end-to-end |
| Child cannot exceed its scope | integration (read-only role refused an edit; child refused delegation) |
| Concurrency limit enforced | integration (limit 1, three queued tasks) |
| Cancellation stops the tree | integration |
| Crash leaves recoverable state | integration (restart) |

## Fixed on the way
- A turn failed after ten minutes of silence even while it waited for the user's review (approvals may take thirty). Silence no longer counts while a tool is running.
- A stop request could be ignored by the provider or arrive before the turn started. The turn is now closed after ten seconds at the latest.
- Tests left hundreds of temporary folders behind; they clean up now.

## Limitations
- Agents cannot run commands, so a finished task is not validated by tests; its report is the agent's own claim.
- Agents share the project folder; there are no worktrees.
- No automatic retry and no per-project limit.
