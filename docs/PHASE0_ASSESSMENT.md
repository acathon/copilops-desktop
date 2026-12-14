# Phase 0 — Repository Assessment, Architecture Reset and Phase 1 Plan

Date: 2026-12-14. Status: **complete**. The product owner approved the revised architecture and chose the GNU Rust toolchain (ADR-017) on 2026-12-14.

## 1. Scope and method
Inspected the repository and every specification file; audited the Windows development machine; verified external technology claims against primary sources (official docs, crate/npm registries, locally installed signed binaries). Each finding below carries its source and date. Claims that could not be verified are labelled as such.

## 2. Repository assessment
- Contents: `CLAUDE.md`, `README.md`, 13 specification documents in `docs/`. **No source code, build files, schema or tests existed.** Nothing had to be preserved for backward compatibility.
- Git: initialized 2026-12-14; remote `https://github.com/acathon/copilops-desktop.git`; baseline spec on `main`, Phase 0 work on `milestone/phase-0-assessment`.
- Product renamed from "Nexus" to **CopilOps Desktop** (ADR-010).

## 3. Development environment (dev machine)
| Item | Finding | Impact |
|---|---|---|
| OS | Windows 11 Enterprise 25H2, build 26200.10251, x64, hypervisor present, 32 GB RAM | Meets MXC process/session isolation minimums (≥ 26200.9278 / 26200.9550). |
| Rust | rustc/cargo 1.99.1, `stable-x86_64-pc-windows-msvc` | OK (copilot-sdk needs ≥ 1.94). |
| MSVC linker | `link.exe` not found; no Visual Studio or Build Tools; no Windows SDK | Not needed: the project uses the GNU toolchain (ADR-017). |
| Rust GNU toolchain | `stable-x86_64-pc-windows-gnu` installed (Rust 1.100.0); WinLibs MinGW-w64 GCC 16.2 (UCRT, POSIX, SEH) on PATH | Probe: `rusqlite` with bundled SQLite built, linked and ran. |
| Node / pnpm | Node 26.12.1, npm 10.8.2, pnpm 10.5.2 (Volta) | OK for Electron 45 tooling. |
| .NET | Runtime 8.0.34 only, no SDK | No longer needed after ADR-011. |
| WebView2 Runtime | 158.0.4370.61 | No longer needed after ADR-011. |
| Git | 2.56.1, credential manager configured; `gh` not installed | Push works over HTTPS. Releases are created as tags; GitHub Releases need `gh` or the web UI. |
| Copilot CLI | 1.0.114 at `%LOCALAPPDATA%\GitHubCopilotCLI\copilot.exe`, signed "GitHub, Inc." | OK. **First `copilot` on PATH is an unsigned shim from another app** (installed by another application), so never resolve binaries via `PATH`. |
| Windows Sandbox | `wsb` CLI installed and responding | Available as a heavyweight sandbox option. |
| Docker / WSL | Present | Not part of v1. |

## 4. Verified technology findings
| Topic | Finding | Source | Date |
|---|---|---|---|
| Claude Desktop tech | Electron app: Chromium resources, `resources/app.asar`, Squirrel updater (local install `app-19.9903.1`). | Local inspection of `%LOCALAPPDATA%\AnthropicClaude` | 2026-12-14 |
| Mistral Vibe Desktop | Electron app (v1.9.0, signed "Mistral AI SAS"): Chromium resources, `LICENSE.electron.txt`, `app.asar`; packaged with electron-builder (NSIS uninstaller, `elevate.exe`) and electron-updater (`app-update.yml`, generic HTTPS feed). Agent runtime is a separate sidecar process (`resources/bin/vibe-app-server/vibe-app-server.exe`, a bundled Python app containing `mistral_vibe` and a local harness), plus signed helper binaries in `resources/bin` and plugins made of skills + `mcp.json`. Same shell + sidecar pattern as ADR-011/012. | Local inspection of `%LOCALAPPDATA%\Programs\le-chat-desktop` ; launch: https://www.testingcatalog.com/icymi-mistral-launches-vibe-desktop-for-macos-and-windows/ | 2026-12-14 |
| Electron | Latest stable 45.7.0 (published 2026-12-09); 46 in beta. | npm registry `electron` | 2026-12-14 |
| Electron security | Checklist: context isolation, sandbox, validate IPC sender origin, CSP, custom protocol instead of `file://`, navigation and window-open restrictions, permission handlers. | https://github.com/electron/electron/blob/main/docs/tutorial/security.md | 2026-12-14 |
| Electron fuses | `RunAsNode`, `nodeOptions`, `nodeCliInspect` can be disabled; `embeddedAsarIntegrityValidation` + `onlyLoadAppFromAsar` recommended together; `grantFileProtocolExtraPrivileges` should be off when not using `file://`. | https://github.com/electron/electron/blob/main/docs/tutorial/fuses.md ; asar-integrity.md | 2026-12-14 |
| Electron process model | `utilityProcess` is for Node children; MessagePorts via `MessageChannelMain`; usual `send`/`invoke` cannot transfer ports. A native Rust binary is spawned with `child_process`. | https://github.com/electron/electron/blob/main/docs/tutorial/process-model.md ; message-ports.md | 2026-12-14 |
| Frontend tooling | React 19.3.1, Vite 8.4.3, TypeScript 7.0.2, Vitest 5.1.2, Playwright 1.66.0, Electron Forge 8.0.1, electron-builder 26.18.0, @electron/fuses 2.1.3. | npm registry | 2026-12-14 |
| Copilot SDK | GA 2026-06-02, six languages incl. Rust. Rust crate `copilot-sdk` 2.0.12 (MIT, 2026-12-11; previews daily); `github-copilot-sdk` deprecated. In-process default "provides neither crash isolation nor a sandbox"; spawned stdio/TCP and `Client::from_streams` available; permission handler, `PreToolUse` hooks, host tools, streaming, resume, abort. | `COPILOT_INTEGRATION.md` §8 (S2–S5) | 2026-12-14 |
| Copilot ACP | `copilot --acp`, stdio NDJSON or TCP, **public preview**. ACP permission requests are advisory; agents run tools themselves. | S1, S6, S7 | 2026-12-14 |
| ACP Rust crate | `agent-client-protocol` 5.9.0 (Apache-2.0), client and agent sides. | crates.io / docs.rs | 2026-12-14 |
| MXC | Microsoft Execution Containers: Rust core, embeddable crate `mxc-sdk` 1.2.0 (MIT, 2026-12-04); Windows default backend `processcontainer`; experimental Windows Sandbox / microVM / Hyperlight backends; path allow/deny lists; outbound network controls; required diagnostic telemetry in release builds. Copilot CLI's `--sandbox` uses it. | https://github.com/microsoft/mxc (README, docs/backends/process-container/os-version-support.md); crates.io; S1 | 2026-12-14 |

Not verified: whether MXC on Windows uses AppContainer or BaseContainer internally (the backend index page returned 404); whether `aka.ms/ghcp-sandbox-os-support` lists Copilot CLI sandbox support (it redirects to a Windows update KB page that does not mention it).

## 5. Revised architecture (summary)
Electron main + preload (TypeScript) and a React renderer form a thin, hardened shell. The standalone Rust runtime owns all authority and talks to main over private stdio JSON-RPC. Copilot runs out of process, launched by the runtime inside a sandbox, with every tool call routed through the Rust harness. Full details: `ARCHITECTURE.md`, `ELECTRON_SECURITY.md`, `API_PROTOCOL.md`, `COPILOT_INTEGRATION.md` §8.1, `SANDBOX_DESIGN.md` §5.1, `DATA_MODEL.md` §1.1.

## 6. Migration record: WinUI 3 + WebView2 → Electron
No WinUI code existed, so the migration is a specification change only.

| Former assumption | Location | Replacement |
|---|---|---|
| Shell = WinUI 3 hosting WebView2 | CLAUDE.md, README, ARCHITECTURE §2, DECISIONS ADR-002 | Electron main + preload; ADR-002 superseded by ADR-011 |
| WebView2 host integration & secure communication | ARCHITECTURE §4/§7 | `contextBridge` preload API + `app://` protocol + CSP (`ELECTRON_SECURITY.md`) |
| UI ⇄ runtime via WebView2 messaging relayed by the native shell | API_PROTOCOL §1–2 | Electron IPC (2 allowlisted channels) + stdio JSON-RPC (ADR-012) |
| Windows App SDK / .NET toolchain verification | ARCHITECTURE §7, ROADMAP Phase 0 | Electron/Node/Rust toolchain verification (this document §3–4) |
| Phase 1 "WinUI 3 shell", "WebView2 host" | ROADMAP | Electron shell with security baseline; React renderer |
| Native OS integration (dialogs, notifications) in WinUI | ARCHITECTURE §3 | Electron `dialog`, `Notification`, `Tray`, title-bar overlay |

Unchanged by design: product requirements, UI/UX surfaces, agent architecture, Rust runtime authority, project isolation, the sandbox vs worktree distinction, SQLite persistence.

## 7. Risks and unknowns
| Risk | Severity | Mitigation |
|---|---|---|
| GNU toolchain compatibility of native dependencies | Medium | Check each native crate on `x86_64-pc-windows-gnu` before adopting it; ship without MinGW runtime DLLs (ADR-017). |
| Copilot SDK churn (multiple releases per day, package rename GitHub → Microsoft, protocol version conflicts in docs) | High | Pin exact versions; adapter boundary; contract tests on upgrade. |
| Sandbox provider unproven (MXC guarantees, per-host network filtering, telemetry) | High | Phase 5 spike against `SANDBOX_DESIGN.md` §8; autonomous execution stays disabled until it passes. |
| Copilot built-in tools bypassing CopilOps authorization | High | Out-of-process runtime in sandbox + `PreToolUse` deny + restricted built-ins; prove with a test that a read-only shell command is interceptable. |
| Renderer compromise via untrusted content | Medium | `ELECTRON_SECURITY.md` (CSP, no raw HTML, native dialog for high-risk approvals, operation-hash-bound approvals). |
| Electron footprint (disk ~100+ MB, idle memory) | Medium | Measure in Phase 1; lazy-load heavy views (editor, dashboard). |
| Copilot runtime redistribution terms | Medium | Use the user's installed, signed CLI until terms are confirmed. |
| Name "CopilOps" derives from the "Copilot" trademark | Medium | Trademark/brand review before any public release. |
| Low free disk space on the dev machine (~1 GB free on C:) | High | Builds need several GB (Rust target, Electron, node_modules). Product owner to free space; debug builds use line-tables-only debug info. |
| Cargo build scripts blocked from executing inside the checkout ("Access denied") | Medium | Rust build output lives outside the repo (`%LOCALAPPDATA%\copilops-dev\target`, via `scripts/cargo.mjs`); override with `CARGO_TARGET_DIR`. |

## 8. Phase 1 plan — Desktop foundation
### 8.1 Prerequisites
1. Rust `stable-x86_64-pc-windows-gnu` toolchain (pinned by `rust-toolchain.toml`) and MinGW-w64 GCC (UCRT) on PATH (ADR-017). Present on the dev machine.
2. Node.js ≥ 22 and pnpm.
3. Architecture approved by the product owner on 2026-12-14.

### 8.2 Increments (each builds and is pushed to `milestone/phase-1-desktop-foundation`)
1. Monorepo skeleton: pnpm workspace, Cargo workspace, lint/format, CI script (`pnpm verify` = typecheck + tests + cargo test).
2. `copilops-protocol` crate + generated TS types + allowlist; stdio JSON-RPC transport; `app.handshake`, `app.get_status`.
3. `copilops-runtime`: SQLite open + embedded migrations (`0001_initial.sql`), `project.*`, `settings.*`, `events.resync`; Job Object for children.
4. Electron main: security baseline (webPreferences, `app://`, CSP, navigation lock, permission handlers, IPC sender validation), runtime supervisor (spawn by absolute path, handshake, restart with backoff, shutdown).
5. Renderer: tokens (dark default), three-panel resizable layout, sidebar navigation, project tabs, runtime status indicator, empty/loading/reconnecting states. Future features appear as clearly labelled disabled entries, never fake actions.
6. Packaging with Electron Forge (fuses flipped, asar integrity), unsigned dev build; signing hooked up when a certificate exists.
7. Tests and docs; merge to `main`, tag `v0.1.0`.

### 8.3 Acceptance criteria
1. On a clean checkout with prerequisites installed: `pnpm install`, `pnpm verify` and `cargo test --workspace` pass on Windows 11 x64.
2. The app launches; the runtime starts, completes the handshake, and the UI shows "Runtime connected".
3. Killing the runtime process shows "Reconnecting…", main restarts it, and the UI resynchronizes without restarting the app.
4. Quitting the app leaves no `copilops-runtime` process running.
5. Creating two projects, restarting the app, and reopening shows both; migrations apply to an empty database and are no-ops on re-run; the schema triggers reject a cross-project child execution and audit updates.
6. Multiple project tabs can be open; switching tabs preserves per-tab UI state (panel sizes, scroll, draft text).
7. Protocol contract tests pass: valid request, invalid payload, unsupported version, unknown command, oversized message, command before handshake, `events.resync` ordering.
8. Shell security tests pass (`ELECTRON_SECURITY.md` §12), including fuse read-back on the packaged build.
9. A Playwright Electron smoke test launches the packaged app, creates a project and sees it listed.
10. Idle baseline (memory of all app processes, cold start time) is measured and recorded in the docs; no performance claims beyond the measurement.
11. Docs match the implementation.

Out of scope for Phase 1: Copilot integration (Phase 2), sandboxed execution (Phase 5), editor, dashboard.

## 9. Decisions requested
1. Approve the Electron architecture and security baseline (ADR-011, `ELECTRON_SECURITY.md`).
2. Approve the IPC transport (ADR-012).
3. Approve the Copilot integration direction (ADR-013) and the sandbox candidate (ADR-014).
4. Approve the frontend stack details (ADR-015), in particular CSS Modules + Radix instead of a utility-CSS framework.
5. ~~Install the MSVC Build Tools~~ Superseded: the GNU toolchain is used (ADR-017).
