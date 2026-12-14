# CopilOps Desktop — AI Engineering Workspace

CopilOps Desktop is a Windows-first, local-first AI desktop workspace. It provides a conversational interface for working with AI agents, projects, tasks, code, and tools while a Rust runtime enforces execution policy and isolation.

> Product name: **CopilOps Desktop** (renamed from the working name "Nexus" on 2026-12-14; see ADR-010). Short form "CopilOps" is used for internal identifiers such as the extension API.

## Product principles
- Conversation-first, not IDE-first.
- Standalone desktop experience, not a VS Code Workbench clone.
- Copilot CLI/SDK is an execution integration, not the application's authority.
- Rust owns orchestration, permissions, execution, sandboxing, persistence, and audit.
- Agents propose; the runtime authorizes.
- Multiple projects can be open together without sharing project data.
- Agent activity is visible in conversations and in a dedicated dashboard.

## Locked technology direction
- Windows-first desktop app: Electron (TypeScript main + preload), following the desktop technology direction of Claude Desktop (ADR-011).
- Frontend: React + TypeScript + HTML/CSS, built with Vite.
- Runtime: Rust sidecar process, independent of Electron; owns orchestration, security, sandboxing, execution.
- Persistence: SQLite, owned by the Rust runtime.
- Initial agent runtime: official GitHub Copilot SDK (Rust crate) driving an out-of-process, sandboxed Copilot runtime.
- Editor: optional, on-demand; evaluate Monaco or CodeMirror 6.

## Documentation map
- `CLAUDE.md` — instructions for Claude Code.
- `docs/PRODUCT_SPEC.md` — product requirements and user journeys.
- `docs/ARCHITECTURE.md` — system boundaries and component architecture.
- `docs/UI_UX_SPEC.md` — visual and interaction specification.
- `docs/AGENT_ORCHESTRATION.md` — agents, delegation, scheduling, lifecycle.
- `docs/HARNESS_SECURITY.md` — authorization, policy, approvals, threat model.
- `docs/SANDBOX_DESIGN.md` — execution isolation requirements.
- `docs/COPILOT_INTEGRATION.md` — Copilot adapter requirements and verification checklist.
- `docs/EXTENSION_COMPATIBILITY.md` — realistic VS Code extension and integration strategy.
- `docs/DATA_MODEL.md` — initial persistence model.
- `docs/API_PROTOCOL.md` — UI/runtime IPC contract.
- `docs/ELECTRON_SECURITY.md` — Electron shell security architecture.
- `docs/PHASE0_ASSESSMENT.md` — Phase 0 findings, migration record and Phase 1 plan.
- `docs/schema/0001_initial.sql` — initial SQLite schema draft.
- `docs/TESTING_STRATEGY.md` — test layers and acceptance scenarios.
- `docs/ROADMAP.md` — milestones and exit criteria.
- `docs/DECISIONS.md` — architectural decision records.

## Getting started with Claude Code
1. Open the repository root in Claude Code.
2. Ensure `CLAUDE.md` and `docs/` are present.
3. Ask Claude Code to execute the **Phase 0 / Repository Assessment** in `docs/ROADMAP.md`.
4. Review the findings and approve the proposed Phase 1 plan before broad implementation.

Do not assume the technology stack can be built on the current machine until the toolchain and Windows SDK requirements have been checked.

## Status
- Phase 0 (assessment, architecture reset to Electron): complete.
- Phase 1 (desktop foundation): complete, released as `v0.1.0` (`docs/PHASE1_REPORT.md`, screenshots in `docs/screenshots/`).
- Phase 2 (Copilot integration): next.

## Development
| Command | What it does |
|---|---|
| `pnpm install` | Installs dependencies and the Electron binary |
| `pnpm dev` | Builds the runtime, starts the Vite dev server and Electron |
| `pnpm verify` | Protocol drift check, rustfmt, Rust tests, TypeScript checks, unit tests |
| `pnpm e2e` | Builds everything and runs the Playwright end-to-end suite |
| `pnpm screenshots` | Captures the current milestone's UI screenshots into `docs/screenshots/<milestone>/` |
| `pnpm protocol:gen` | Regenerates TypeScript protocol types from the Rust crate |
| `node scripts/cargo.mjs build --release -p copilops-runtime` then `pnpm --filter copilops-desktop package` | Packages the app (fuses flipped) into `apps/desktop/out/` |
| `node scripts/smoke-packaged.mjs` | Smoke-tests the packaged app: start time, idle memory, no orphaned runtime |

## Build prerequisites
- Rust toolchain `stable-x86_64-pc-windows-gnu` (pinned in `rust-toolchain.toml`) and MinGW-w64 GCC (UCRT) on `PATH` — see ADR-017.
- Node.js ≥ 22 and pnpm.
- Run cargo through `node scripts/cargo.mjs …` (or `pnpm rust:test`), which builds into `%LOCALAPPDATA%\copilops-dev\target` instead of the checkout. Set `CARGO_TARGET_DIR` to override. No feature should be described as implemented until it exists and passes its acceptance tests.
