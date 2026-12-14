# System Architecture

> Revised 2026-12-14 (ADR-011): the desktop shell is **Electron + TypeScript + React**. The WinUI 3 + WebView2 shell (ADR-002) is superseded. No WinUI code was ever written; see `docs/PHASE0_ASSESSMENT.md` §6 for the migration record.

## 1. Architectural principles
1. The Rust runtime is the application authority. Electron is a shell and a client.
2. The UI is a client of a versioned local protocol. It never authorizes anything.
3. The Rust runtime is independent of Electron: it builds, runs and is tested without Electron, through the same protocol.
4. Agent runtimes are replaceable adapters.
5. Security policy is enforced outside AI models, in Rust and by OS isolation.
6. Project data is isolated even though scheduling is global.
7. Prefer a modular monolith over distributed services for the local desktop product.
8. Persist durable state and recover interrupted executions safely.

## 2. Process model

```text
┌──────────────────────── Electron app (one per user session) ───────────────────────┐
│                                                                                     │
│  Renderer process (sandboxed, contextIsolation, no Node)                            │
│    React UI  ──►  window.copilops (typed API exposed by preload via contextBridge)  │
│                         │  ipcRenderer.invoke('copilops:request') / 'copilops:event'│
│  ───────────────────────┼─────────────────────────────────────────────────────────  │
│  Main process (TypeScript, thin shell)                                              │
│    window/tray/menus/dialogs/notifications, app:// protocol, CSP, navigation lock,  │
│    IPC sender + envelope validation, command allowlist, runtime supervisor          │
│                         │  stdin/stdout pipes: JSON-RPC 2.0, NDJSON framing         │
└─────────────────────────┼───────────────────────────────────────────────────────────┘
                          ▼
┌──────────────── copilops-runtime.exe (Rust sidecar, standalone binary) ────────────┐
│  api • orchestrator • agents • harness (policy/approvals) • execution • sandbox    │
│  copilot adapter (official copilot-sdk crate) • persistence (SQLite) • audit       │
│                         │ spawns, inside an OS sandbox                              │
│                         ▼                                                           │
│  Copilot runtime process(es), tool processes, MCP servers  (untrusted workers)      │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

Trust levels, from most to least trusted: Rust runtime → Electron main → renderer → agent/tool processes. The runtime does **not** trust the main process to have authorized anything; it re-validates every command (see `docs/ELECTRON_SECURITY.md` §7).

## 3. Logical components

### Electron main process (shell)
Native window lifecycle (frameless window with Windows title-bar overlay), tray, menus, OS dialogs, notifications, deep links, auto-update, and the runtime supervisor. It serves the UI from a custom `app://` protocol, enforces CSP and navigation rules, validates IPC senders and message envelopes, and relays protocol traffic between renderer and runtime. It contains **no business logic**, does not open the database, and never executes agent or tool commands.

### Preload script
Exposes a minimal typed API (`window.copilops`) through `contextBridge`: `request(command, payload)`, `cancel(requestId)`, `onEvent(listener)`, plus a few shell-only calls (window controls, open-external with confirmation). No raw `ipcRenderer`, no Node APIs.

### Renderer (React UI)
React 19 + TypeScript + Vite. Renders navigation, conversations, projects, tasks, Agent Dashboard, approvals, integrations and the optional editor. It holds only UI state and data it received through the protocol. It cannot reach the network, the filesystem or the runtime except through `window.copilops`.

### Rust runtime (`copilops-runtime`)
Owns domain logic, scheduling, agent lifecycle, tool authorization, approvals, sandbox lifecycle, persistence, event delivery, audit and recovery. It is a standalone executable with a stdio JSON-RPC interface, so it can be driven by Electron, by integration tests, or by a headless CLI harness.

### Agent runtime adapter
The initial adapter uses the official Copilot SDK for Rust (`copilot-sdk` crate) and translates provider events and capabilities into CopilOps domain types. The Copilot runtime runs **out of process** (never the SDK's in-process mode, which the SDK documents as providing "neither crash isolation nor a sandbox") and inside a CopilOps-controlled sandbox. Details: `docs/COPILOT_INTEGRATION.md`.

### Execution environment
A sandbox abstraction provides controlled filesystem, process, network and resource boundaries. Primary candidate: Microsoft Execution Containers (`mxc-sdk` crate), validated by a Phase 5 spike. Job Objects guarantee process-tree teardown. A Git worktree may be used for branch isolation but is not a security boundary.

### Persistence
SQLite, owned exclusively by the Rust runtime (`rusqlite`, bundled SQLite, WAL mode, foreign keys on). Electron never opens the database. Secrets live in Windows Credential Manager behind a Rust credential broker; the database stores references only.

## 4. Repository layout (proposed for Phase 1)

```text
/apps/desktop            Electron main + preload (TypeScript)
/apps/desktop/renderer   React UI (Vite)
/packages/protocol       Generated TypeScript protocol types + envelope validators
/packages/ui             Design tokens and shared React components (only if reuse demands it)
/crates/copilops-protocol  Protocol types (serde + schemars) — source of truth
/crates/copilops-runtime   Runtime library + `copilops-runtime` binary
/docs                    Specifications and ADRs
```

Rust crates start as one runtime crate with modules; split further only when build times or boundaries justify it.

## 5. Rust module boundaries (inside `copilops-runtime`)
- `app`: lifecycle, configuration, startup, shutdown.
- `api`: stdio transport, JSON-RPC dispatch, protocol versioning, event stream.
- `domain`: shared entities and value types.
- `orchestrator`: plans, scheduling, delegation, concurrency.
- `agents`: definitions, registry, lifecycle.
- `harness`: policies, authorization, approvals.
- `execution`: process lifecycle, cancellation, monitoring, Job Objects.
- `sandbox`: sandbox providers and isolation contracts.
- `copilot`: Copilot SDK adapter and authentication status.
- `projects`: project registry and repository metadata.
- `tasks`: task workflow and dependencies.
- `integrations`: MCP and external tool adapters.
- `skills`: skill loading and validation.
- `validation`: build, test, lint and quality gates.
- `persistence`: SQLite repositories and migrations.
- `audit`: security and execution audit trail.
- `credentials`: Windows Credential Manager broker.

## 6. Dependency direction
- Renderer → preload API → protocol types only.
- Main → runtime supervisor + protocol envelope; never domain logic.
- Runtime `api` → application services → `domain` interfaces.
- Orchestrator → agent adapter, harness, execution, persistence interfaces.
- Agent adapters → provider SDK; never bypass the harness.
- Execution → sandbox and process abstractions.
- `domain` depends on nothing provider-, UI- or Electron-specific.

## 7. Execution flow
1. Renderer calls `window.copilops.request('conversation.send_message', …)`.
2. Main validates the sender frame, the envelope and the command allowlist, then forwards it over stdio.
3. Runtime `api` validates version, payload schema and project identity.
4. The application service resolves project-scoped context.
5. The orchestrator creates an execution record.
6. The Supervisor proposes a plan; the runtime validates and persists it.
7. The scheduler assigns eligible tasks.
8. The Copilot adapter starts a sandboxed session with a scoped execution context.
9. Every tool request is intercepted (SDK `PreToolUse` hook + permission handler) and authorized by the harness.
10. Approved tools execute inside the assigned sandbox.
11. Events are normalized, persisted and streamed to main, which forwards them to the renderer.
12. Validation runs.
13. The runtime sets task/execution state according to policy and results.

## 8. Runtime supervision
- Main spawns the runtime by absolute path from the install directory (never via `PATH`), with a private stdio pipe and a sanitized environment. The runtime exits when its stdin closes, so it cannot outlive the main process, even after a hard kill (verified in Phase 1). The runtime places its own child processes in kill-on-close Job Objects.
- Handshake: `app.handshake` exchanges protocol versions and a per-launch session nonce before any other command.
- If the runtime exits unexpectedly, main reports `runtime.disconnected` to the UI, restarts it with bounded exponential backoff, and the UI resynchronizes from the last event sequence number.
- On app quit, main sends `app.shutdown`, waits a bounded time, then terminates the process.

## 9. Reliability
- Persist execution state transitions.
- Use correlation IDs and idempotency keys where appropriate.
- Support cancellation and graceful shutdown.
- Detect orphaned child processes (Job Objects make orphaning structurally impossible for sandboxed work).
- Recover interrupted executions into a safe resumable or failed state.
- Never silently replay non-idempotent operations after a crash.
- Maintain durable audit records for security-relevant events.

## 10. Technology verification
Verified findings with sources and dates are in `docs/PHASE0_ASSESSMENT.md` and `docs/COPILOT_INTEGRATION.md`. Re-verify before relying on:
- Electron security defaults and fuses for the pinned Electron major.
- `copilot-sdk` API (the crate releases several times a day; pin exact versions).
- MXC Windows backend guarantees on the supported Windows builds.
- MCP transport choices.
