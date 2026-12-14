# Architecture Decision Records

Record significant decisions here. Each decision should include date, status, context, options, decision, consequences, and validation evidence.

## ADR-001 — Standalone desktop product
- Status: Accepted
- Decision: CopilOps Desktop is a standalone AI desktop application, not a VS Code fork or Workbench clone.
- Consequence: Main UI is a custom conversational workspace. VS Code extension compatibility is a separate subsystem.

## ADR-002 — Desktop technology direction
- Status: Accepted
- Decision: Windows-first WinUI 3 shell with WebView2 frontend and Rust sidecar runtime.
- Consequence: Native shell handles OS integration; TypeScript UI handles product surfaces; Rust owns domain and execution logic.

## ADR-003 — Persistence
- Status: Accepted
- Decision: SQLite for local application state.
- Consequence: Use migrations, recovery tests, and OS-protected credential storage for secrets.

## ADR-004 — Copilot as initial provider
- Status: Accepted
- Decision: Use official supported GitHub Copilot CLI/SDK interfaces behind a provider adapter.
- Consequence: Verify current SDK/CLI capabilities before implementation. Keep provider-specific types out of core domain logic.

## ADR-005 — Runtime authority
- Status: Accepted
- Decision: Rust runtime owns scheduling, policy, tool authorization, execution, sandboxing, persistence, and audit.
- Consequence: Agents can propose but cannot authorize themselves.

## ADR-006 — Global scheduler, isolated projects
- Status: Accepted
- Decision: Agent capacity is globally scheduled, while project context, repositories, credentials, worktrees, executions, approvals, and data remain isolated.
- Consequence: Every execution is project-bound; child executions inherit and cannot change project scope.

## ADR-007 — Agent presentation
- Status: Accepted
- Decision: Show contextual agent activity in conversations and provide a dedicated Agent Dashboard.
- Consequence: Users can keep conversations focused while retaining deep operational visibility.

## ADR-008 — Optional editor
- Status: Accepted
- Decision: Code editor is available on demand rather than permanently occupying the main workspace.
- Consequence: Evaluate embeddable editor technology without recreating the full VS Code Workbench.

## ADR-009 — Sandbox is distinct from worktree
- Status: Accepted
- Decision: Git worktrees are for parallel Git workflows, not security isolation.
- Consequence: Execution must use a separately validated OS-level sandbox. Unsafe autonomous execution is disabled if isolation is unavailable.

## ADR-010 — Product name
- Status: Accepted
- Date: 2026-12-14
- Decision: The product is named **CopilOps Desktop**, replacing the working name "Nexus". "CopilOps" is the short form for internal identifiers (crate/namespace prefixes, the native extension API).
- Consequence: Documentation uses the new name. The repository folder name is unchanged. The name derives from "Copilot", a GitHub/Microsoft trademark; check brand and trademark guidance before any public release.

## Open decisions
- Exact local IPC transport.
- Exact Windows sandbox provider.
- Frontend framework and component library.
- Embedded editor choice.
- VS Code extension compatibility mechanism.
- Global concurrency defaults.
- Packaging and update mechanism.

Do not mark open decisions accepted without documenting evidence and trade-offs.
