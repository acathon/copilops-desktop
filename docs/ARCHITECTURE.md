# System Architecture

## 1. Architectural principles
1. Rust runtime is the application authority.
2. UI is a client of a versioned local protocol.
3. Agent runtimes are replaceable adapters.
4. Security policy is enforced outside AI models.
5. Project data is isolated even though scheduling is global.
6. Prefer a modular monolith over distributed services for the local desktop product.
7. Persist durable state and recover interrupted executions safely.

## 2. Logical components

### Desktop shell
WinUI 3 hosts WebView2, manages native window lifecycle, OS dialogs, notifications, and secure local runtime startup/shutdown.

### Frontend
TypeScript UI renders navigation, conversations, projects, tasks, Agent Dashboard, approvals, integrations, and optional editor surfaces. It does not execute shell commands or make authorization decisions.

### Rust runtime
Owns domain logic, scheduling, agent lifecycle, tool authorization, sandbox lifecycle, persistence, event delivery, audit, and recovery.

### Agent runtime adapter
Initial adapter wraps documented GitHub Copilot CLI/SDK functionality. The adapter translates provider-specific events and capabilities into CopilOps domain types.

### Execution environment
A sandbox abstraction provides controlled filesystem, process, network, and resource boundaries. A worktree may be used for Git workflow but is not itself a security boundary.

### Persistence
SQLite stores projects, conversations, tasks, executions, policies, approvals, events, and metadata. Secrets are stored in OS-protected credential storage, not plaintext database fields.

## 3. Suggested Rust module boundaries
- `app`: lifecycle, configuration, startup.
- `api`: IPC transport, commands, events, protocol types.
- `domain`: shared domain entities and value types.
- `orchestrator`: plans, scheduling, delegation, concurrency.
- `agents`: definitions, registry, lifecycle.
- `harness`: policies, authorization, approvals.
- `execution`: process lifecycle, cancellation, monitoring.
- `sandbox`: sandbox providers and isolation contracts.
- `copilot`: CLI/SDK adapter and authentication integration.
- `projects`: project registry and repository metadata.
- `tasks`: task workflow and dependencies.
- `integrations`: MCP and external tool adapters.
- `skills`: skill loading and validation.
- `validation`: build, test, lint, and quality gates.
- `persistence`: SQLite repositories and migrations.
- `audit`: security and execution audit trail.
- `events`: event bus and durable event handling.

These may be modules in one or more crates. Decide after inspecting the repository; do not create a crate per folder automatically.

## 4. Dependency direction
- Frontend -> IPC contract only.
- Desktop shell -> runtime lifecycle and WebView host integration.
- API -> application services.
- Application services -> domain interfaces.
- Orchestrator -> agent adapter, policy service, execution service, persistence interfaces.
- Agent adapters -> provider SDK/CLI; never directly bypass policy.
- Execution service -> sandbox and process abstractions.
- Domain must not depend on UI or provider-specific SDK types.

## 5. Execution flow
1. UI submits a command with project and conversation identifiers.
2. API validates message shape and identity.
3. Application service resolves project-scoped context.
4. Orchestrator creates an execution record.
5. Supervisor proposes a plan.
6. Runtime validates and persists the plan.
7. Scheduler assigns eligible tasks.
8. Agent adapter starts a session with a scoped execution context.
9. Tool requests are intercepted and authorized.
10. Approved tools execute inside the assigned environment.
11. Events are normalized, persisted, and streamed to UI.
12. Validation runs.
13. Runtime marks task/execution state according to policy and results.

## 6. Reliability
- Persist execution state transitions.
- Use correlation IDs and idempotency keys where appropriate.
- Support cancellation and graceful shutdown.
- Detect orphaned child processes.
- Recover interrupted executions into a safe resumable or failed state.
- Never silently replay non-idempotent operations after a crash.
- Maintain durable audit records for security-relevant events.

## 7. Technology verification
Before implementation, verify current supported requirements for:
- WinUI 3 and Windows App SDK.
- WebView2 hosting and secure communication.
- Rust toolchain and Windows targets.
- Copilot CLI/SDK capabilities and licensing/authentication constraints.
- MCP protocol and selected transport.
- Sandbox options on supported Windows editions.

Record sources and verification dates in `docs/COPILOT_INTEGRATION.md` and the relevant ADRs.
