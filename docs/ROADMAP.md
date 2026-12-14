# Implementation Roadmap

## Phase 0 — Repository and feasibility assessment

### Tasks
- Inspect repository and current implementation.
- Inspect local development environment and Windows toolchain.
- Identify reusable components and constraints.
- Verify official Copilot CLI/SDK integration options.
- Verify WinUI 3, WebView2, Rust, and IPC requirements.
- Research Windows sandbox options.
- Assess VS Code extension compatibility realistically.
- Propose architecture and module boundaries.
- Draft initial schema and IPC contract.
- Identify risks and unknowns.

### Deliverables
- Repository assessment.
- Verified technology findings with source URLs and dates.
- Architecture proposal.
- Sandbox comparison.
- Extension compatibility recommendation.
- Initial schema.
- IPC proposal.
- Phase 1 plan and acceptance criteria.

### Exit criteria
No major architectural assumption remains unexamined. Existing code and constraints are understood.

## Phase 1 — Desktop foundation
- WinUI 3 shell.
- WebView2 host.
- TypeScript UI foundation.
- Rust sidecar lifecycle.
- Secure local IPC.
- SQLite migrations.
- Design tokens and component foundations.
- Main three-panel shell.
- Project tabs and navigation.

Exit: application launches, UI communicates with Rust, persistence works, and tests pass.

## Phase 2 — Copilot integration
- Provider adapter.
- Authentication status.
- Session creation and continuation where supported.
- Streaming.
- Model discovery where supported.
- Cancellation and errors.
- Conversation persistence.

Exit: real authenticated Copilot conversation works through the adapter.

## Phase 3 — Projects and coding workspace
- Project registry.
- Repository metadata.
- Project instructions.
- Work and Code sessions.
- Optional editor.
- Terminal integration through runtime.
- Git status and diff.

Exit: user can complete a basic repository-aware coding task with reviewable changes.

## Phase 4 — Orchestration
- Supervisor planning.
- Task creation.
- Specialized agent definitions.
- Scheduling.
- Delegation.
- Subagent tracking.
- Concurrency and cancellation.

Exit: multiple real agent executions are scheduled and observable.

## Phase 5 — Harness and isolation
- Policy engine.
- Tool authorization.
- Approval queue.
- Sandbox provider.
- Filesystem/process/network controls.
- Audit trail.
- Recovery.

Exit: security acceptance tests pass; unsafe execution is disabled if isolation cannot be guaranteed.

## Phase 6 — Agent Dashboard and Kanban
- Agent dashboard.
- Hierarchy and execution details.
- Contextual agent activity.
- Kanban board.
- Task dependencies.
- Validation and review states.

Exit: users can manage and inspect multi-agent work end to end.

## Phase 7 — Integrations
- MCP management.
- Skills.
- Custom agents.
- Native extension API.
- Tested compatibility bridge if justified.

Exit: integrations are permissioned, observable, and documented.

## Phase 8 — Production readiness
- Performance profiling.
- Security review.
- Installer and packaging.
- Updates.
- Crash recovery validation.
- Documentation.
- Release checklist.

Exit: repeatable release build and acceptance suite pass.

## Working protocol for Claude Code
For each phase:
1. Inspect current state.
2. State the intended change.
3. List acceptance criteria.
4. Implement the smallest coherent slice.
5. Build and test.
6. Fix regressions.
7. Update docs.
8. Summarize results and remaining risks.

Do not silently skip phases. Do not claim future-phase functionality is implemented.
