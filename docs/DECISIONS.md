# Architecture Decision Records

Record significant decisions here. Each decision should include date, status, context, options, decision, consequences, and validation evidence.

## ADR-001 — Standalone desktop product
- Status: Accepted
- Decision: CopilOps Desktop is a standalone AI desktop application, not a VS Code fork or Workbench clone.
- Consequence: Main UI is a custom conversational workspace. VS Code extension compatibility is a separate subsystem.

## ADR-002 — Desktop technology direction
- Status: **Superseded by ADR-011** (2026-12-14)
- Decision (historical): Windows-first WinUI 3 shell with WebView2 frontend and Rust sidecar runtime.
- Consequence: No WinUI 3 code was written; the specs were migrated (see `PHASE0_ASSESSMENT.md` §6).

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

## ADR-011 — Electron + TypeScript + React desktop shell
- Status: Accepted (product-owner decision, 2026-12-14)
- Context: The product should follow the desktop technology direction of Claude Desktop and Mistral Vibe Desktop. Local install inspection confirmed both are Electron apps: Claude Desktop (Chromium runtime, `app.asar`, Squirrel updater) and Vibe Desktop 1.9.0 (electron-builder/NSIS, electron-updater, with its agent runtime as a separate sidecar executable). The WinUI 3 route also needed the .NET SDK, Windows App SDK and C#/XAML skills for a shell whose UI is a web app anyway.
- Options: WinUI 3 + WebView2 (ADR-002); Tauri (Rust + system WebView2); Electron.
- Decision: Electron (TypeScript main + preload), React 19 + TypeScript + Vite renderer, HTML/CSS styling. Rust runtime stays a separate sidecar process, independent of Electron. SQLite stays in Rust.
- Consequences: Bundled Chromium gives consistent rendering and mature desktop APIs (tray, notifications, title-bar overlay, auto-update) at the cost of a larger install (~100+ MB) and higher idle memory, to be measured in Phase 1. A strict Electron security baseline is mandatory (`ELECTRON_SECURITY.md`). The shell remains Windows-first; macOS/Linux become feasible later but are out of scope until a sandbox provider exists there.

## ADR-012 — Local IPC transport
- Status: Proposed (awaiting approval)
- Decision: Renderer ⇄ main over Electron IPC (two allowlisted channels via `contextBridge`); main ⇄ runtime over JSON-RPC 2.0 on the runtime's private stdin/stdout with NDJSON framing. Protocol types are generated from Rust.
- Rejected: localhost HTTP/WebSocket (unauthenticated listener), named pipes (unneeded ACL/squatting surface), napi-rs addon (couples runtime to Electron, no crash isolation, no headless runtime).
- Validation: contract tests in `API_PROTOCOL.md` §10.

## ADR-013 — Copilot integration through the official Rust SDK, out of process
- Status: Proposed (awaiting approval; Phase 2 spike validates)
- Context: The official Copilot SDK is GA (GitHub changelog 2026-06-02) with an official Rust crate (`copilot-sdk`, MIT; 2.0.12 stable on 2026-12-11). It offers deny-by-default permission handling, `PreToolUse` hooks that can deny any tool call, host-registered tools, session create/resume, streaming events, model listing and abort. Its default in-process mode "provides neither crash isolation nor a sandbox". ACP (`copilot --acp`) is public preview, and its permission requests do not cover commands the CLI deems read-only.
- Decision: Use `copilot-sdk` from the Rust runtime with an out-of-process Copilot runtime that CopilOps launches inside its own sandbox (`Client::from_streams` or a spawned-stdio launcher shim; spike decides). Route `PreToolUse` and permission requests to the harness. Restrict built-in tools with `available_tools`/`excluded_tools` and provide effectful operations as CopilOps-registered tools executed by Rust. Pin exact SDK versions.
- Consequences: Agent authority stays in Rust; the Copilot process is an untrusted worker. Requires a Copilot subscription or BYOK per the SDK README. Redistribution of the bundled Copilot runtime is unverified; default to the user's installed, GitHub-signed Copilot CLI until licensing is confirmed.

## ADR-014 — Sandbox provider candidate
- Status: Proposed (awaiting Phase 5 validation spike)
- Decision: Evaluate Microsoft Execution Containers (`mxc-sdk` 1.2.0, MIT, embeddable Rust crate; default Windows backend `processcontainer`) as the primary provider, with Job Objects for process-tree control. Windows Sandbox (`wsb` CLI present on the dev machine) is the heavyweight fallback for high-risk work.
- Open points: exact enforcement guarantees per backend, network per-host filtering, MXC's non-optional diagnostic telemetry in release builds (privacy disclosure needed), and minimum Windows builds (process isolation ≥ 26200.9278 on 25H2).
- Rule: if no provider passes the `SANDBOX_DESIGN.md` acceptance tests, autonomous execution stays disabled.

## ADR-015 — Frontend stack details
- Status: Proposed
- Decision: React 19, TypeScript 7, Vite 8, CSS custom-property design tokens with CSS Modules, native HTML elements first (`<dialog>`) and Radix UI primitives when menus/popovers arrive, self-hosted Google Fonts (Inter, JetBrains Mono), Vitest for unit tests, Playwright (Electron mode) for end-to-end tests. Phase 1 validated this stack (see `PHASE1_REPORT.md`). Packaging with Electron Forge (official tooling) unless the Phase 1 spike finds a blocker, then electron-builder. Both are proven by the reference apps: Claude Desktop ships with Squirrel.Windows, Vibe Desktop with electron-builder + NSIS + electron-updater.

## ADR-016 — Git workflow
- Status: Accepted (product-owner decision, 2026-12-14)
- Decision: One branch per milestone (`milestone/phase-N-<slug>`), pushed to `origin` as work progresses. When a milestone's acceptance criteria pass, it is merged into `main` and tagged as a release. Commits carry no AI co-author or session trailers.

## ADR-017 — Rust toolchain: x86_64-pc-windows-gnu
- Status: Accepted (product-owner decision, 2026-12-14)
- Context: The dev machine has no Visual Studio / Build Tools, so the MSVC target cannot link. The GNU host toolchain (`stable-x86_64-pc-windows-gnu`, Rust 1.100.0) and WinLibs MinGW-w64 GCC 16.2 (UCRT, POSIX threads, SEH) are installed; a probe built and ran `rusqlite` with bundled SQLite 3.50.2.
- Decision: The repository pins `stable-x86_64-pc-windows-gnu` in `rust-toolchain.toml`. C dependencies compile with MinGW-w64 GCC (UCRT flavour, to match the modern Windows CRT).
- Consequences: No Visual Studio needed. Debugging uses gdb/lldb rather than the Visual Studio debugger. Every new native dependency must be checked on the GNU target (Copilot SDK and MXC SDK are checked in Phase 0). The shipped runtime must not depend on MinGW DLLs at run time (static libgcc/winpthread, verified in packaging tests). Authenticode signing is unaffected. Cargo output goes outside the checkout (`scripts/cargo.mjs` sets `CARGO_TARGET_DIR` to `%LOCALAPPDATA%\copilops-dev\target`) because build scripts written inside the checkout were blocked from executing on the dev machine.

## ADR-018 — Work / Code shell and runtime-read attachments
- Status: Accepted (product-owner brief "Match Claude Desktop and Mistral Vibe UI", 2026-12-15)
- Context: The first conversation UI was project-centric with a central sign-in card and did not follow the reference products' composition. The schema already allowed project-less conversations (`conversation.project_id` nullable, `session_type IN ('work','code')`).
- Decision: One shell with two modes. Work conversations have no project and run Copilot in an empty CopilOps-owned folder; Code conversations belong to one project. Navigation (New, Search, Projects, Library, Agents, Tasks, Integrations, Skills), pinned projects (migration 0003, `project.set_pinned`), back/forward history and a Plan execution mode (Copilot `AgentMode::Plan`; tools stay denied) are added. File attachments are picked in a native dialog, but the runtime reads them: only regular UTF-8 files inside the conversation's project, at most 5 × 256 KB, are appended to the prompt. The renderer cannot make the runtime read outside the project, and Copilot never receives a path to open.
- Consequences: The renderer derives per-project and Work lists from one conversation list. Tasks, Skills and MCP integrations show honest empty states until orchestration, the harness and integrations exist (Phases 4–7). The Agent Dashboard is a page, not the whole application.

## ADR-019 — Agent tools run in the runtime; edits need approval until a sandbox exists
- Status: Accepted (2026-12-15)
- Context: Phase 3 needs repository-aware coding, but agent processes must not run before isolation is proven (SANDBOX_DESIGN §6).
- Decision: Code conversations offer Copilot only CopilOps tools (`project_list_files`, `project_read_file`, `project_search`, `project_git_status`, `project_git_diff`, `project_edit_file`, `project_create_file`), registered through the SDK with Rust handlers. Copilot's built-in tools are excluded by the tool allowlist and denied again by the pre-tool hook. Reads run directly, confined to the canonical project folder; edits and new files wait for an allow-once approval bound to that exact change and are re-checked against the file hash before an atomic write. There is no command tool.
- Consequences: This is in-process path policy, not a sandbox: it is enough because no agent-controlled process runs. `HARNESS_SECURITY.md` §4 lists "edit assigned files: allow"; until Phase 5 the stricter rule (approval) applies. Pending approvals expire on restart and are never replayed.

## ADR-020 — On-demand editor: CodeMirror 6
- Status: Accepted (2026-12-15)
- Context: Monaco needs web workers and a large bundle; the renderer's CSP allows no inline styles or eval.
- Decision: CodeMirror 6, loaded only when a file is opened (separate chunk). It is mounted in a shadow root, where it uses constructable stylesheets; in the document it injects `<style>` elements, which the CSP blocks. The CSP stays unchanged.
- Consequences: Global CSS does not reach the editor; it is themed through design-token custom properties, which do.

## ADR-021 — Runtime-managed agents, one conversation per run
- Status: Accepted (2026-12-15)
- Context: AGENT_ORCHESTRATION §9 prefers runtime-managed sessions over provider-managed subagents when isolation and observability matter.
- Decision: A delegated task runs as a turn of its own Code conversation with its own Copilot session, agent definition and tool list. The conversation's main agent acts as the supervisor: it proposes a plan (`project_plan_tasks`), the user approves it, the runtime creates the tasks, and `project_wait_for_tasks` returns the agents' reports. The scheduler starts ready tasks under one global limit (default 3, at most 8) and only when every prerequisite is done.
- Enforcement: tool lists are checked by the runtime on every call, whatever the model asks. Delegated agents never get the delegation tools, so the depth is one. Edits still need the user's approval. Stopping an agent stops what it delegated. After a restart interrupted tasks are failed and queued ones return to To do: nothing starts by itself.
- Consequences: Agents of one project share its working folder; overlapping edits are caught by the file-hash check, not prevented. Worktrees per task need the sandbox work first (Phase 5). There is no separate Supervisor agent.

## Open decisions
- Exact Windows sandbox provider (ADR-014 spike).
- Copilot runtime launch mode and redistribution terms (ADR-013 spike).
- VS Code extension compatibility mechanism (recommendation: none in v1; see `EXTENSION_COMPATIBILITY.md`).
- Global concurrency defaults.
- Installer/update channel (Squirrel.Windows via Forge vs MSIX/NSIS).

Do not mark open decisions accepted without documenting evidence and trade-offs.
