# Phase 1 Report — Desktop Foundation

Date: 2026-12-14. Branch: `milestone/phase-1-desktop-foundation`. Release: `v0.1.0`.
Screenshots: `docs/screenshots/phase-1-desktop-foundation/`.

## 1. Delivered
- **Rust workspace** (`stable-x86_64-pc-windows-gnu`, ADR-017): `copilops-protocol` (types, command/event names, renderer allowlist, JSON Schema export) and `copilops-runtime` (stdio JSON-RPC server, SQLite persistence, projects, settings, persisted events and resync).
- **Protocol codegen**: `pnpm protocol:gen` produces `packages/protocol/src/generated.ts` from the Rust crate; `pnpm protocol:check` fails on drift.
- **Electron shell** (Electron 45.7.0, Chromium 156): hardened main process, sandboxed preload bridge, `app://` protocol, runtime supervisor.
- **React UI** (React 19, Vite 8, TypeScript 7): three resizable panels with keyboard splitters, project tabs, per-project workspaces, native `<dialog>` for adding projects, runtime status and banner, context panel, dark `light-dark()` design tokens, self-hosted Google Fonts (Inter, JetBrains Mono; OFL-1.1).
- **Packaging**: Electron Forge 8 with fuses flipped and asar integrity; the release runtime ships in `resources/`.
- **Tooling**: `pnpm verify`, `pnpm e2e`, `pnpm screenshots`, `node scripts/smoke-packaged.mjs`.

## 2. Acceptance criteria (from `PHASE0_ASSESSMENT.md` §8.3)
| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | `pnpm install`, `pnpm verify`, `cargo test` pass on Windows 11 x64 | Pass | protocol check, rustfmt, 28 Rust tests, typecheck (node/web/e2e), 36 Vitest tests; clippy `-D warnings` clean |
| 2 | App launches; runtime handshake; UI shows "Runtime connected" | Pass | e2e test 1–3; packaged smoke |
| 3 | Killing the runtime shows "Reconnecting…", main restarts it, UI resynchronizes | Pass | e2e "the app reconnects after the runtime crashes"; supervisor unit test |
| 4 | Quitting leaves no runtime process | Pass | e2e (graceful quit) and packaged smoke (hard kill of the main process: runtime exits on stdin EOF) |
| 5 | Projects persist across restarts; migrations apply to an empty DB and are no-ops on re-run; triggers reject cross-project child executions and audit edits | Pass | e2e restart test; Rust migration tests; schema trigger test (Phase 0) |
| 6 | Multiple project tabs; switching preserves per-tab UI state | Pass | e2e: draft text survives tab switches; open tabs restored after restart |
| 7 | Protocol contract tests | Pass | 10 Rust contract tests over stdio (valid, invalid payload, unsupported version, unknown command, oversized message, before handshake, resync ordering, idempotency, settings, shutdown) |
| 8 | Shell security tests, including fuse read-back on the packaged build | Pass | e2e security test (no Node globals, inline script blocked by CSP, network blocked, lifecycle commands rejected, window.open and navigation blocked); `@electron/fuses read` output in §4 |
| 9 | Smoke test of the packaged app | Pass, with deviation | `scripts/smoke-packaged.mjs` (see §3) |
| 10 | Idle baseline measured | Pass | §4 |
| 11 | Docs match implementation | Pass | this report and the updated specs |

## 3. Deviations from the plan (and why)
- **Packaged smoke test is not Playwright.** Playwright attaches to Electron's main process through the Node inspector, which the `EnableNodeCliInspectArguments` fuse disables in the packaged build. Playwright covers the unpackaged production build; a script drives the packaged executable.
- **No kill-on-close Job Object in the Electron main process.** Node cannot create Job Objects without a native addon, which ADR-012 avoids. Instead the runtime exits when its stdin closes, which happens whenever the main process ends (also on a hard kill: verified). The runtime will put its own children (agents, tools) in Job Objects from Phase 2.
- **Runtime signature check before spawn is deferred** to code signing (Phase 8). Until then the runtime is resolved only by absolute path inside the install directory (packaged) or the cargo output (development).
- **Tabs use the ARIA tabs pattern with a roving tabindex, not `focusgroup`.** `focusgroup` is not enabled in Electron 45's Chromium build (verified: the attribute had no effect).
- **No Radix UI yet.** Native `<dialog>` and small, tested patterns covered Phase 1; Radix is added when menus and popovers arrive.
- **Development CSP** adds `'unsafe-inline'` for scripts and styles and `ws://localhost` for Vite HMR. Packaged and production builds use the strict policy (tested).

## 4. Measurements (dev machine, Windows 11 25H2, i5-1145G7, 32 GB)
| Metric | Value |
|---|---|
| Cold start, executable launch → runtime connected (packaged, first run) | 4.4 s (runtime handshake completes 0.3 s after the main process starts) |
| Idle working set, all 5 processes | 380 MB (shell 373 MB, runtime 8 MB) |
| Idle private memory | 216 MB (runtime 2 MB) |
| Packaged sizes | `app.asar` 1.8 MB, `copilops-runtime.exe` 3.7 MB |
| Runtime DLL imports | Windows system DLLs and the Universal CRT only (no MinGW DLLs) |

Packaged fuses (read back with `@electron/fuses`): RunAsNode disabled, EnableCookieEncryption enabled, EnableNodeOptionsEnvironmentVariable disabled, EnableNodeCliInspectArguments disabled, EnableEmbeddedAsarIntegrityValidation enabled, OnlyLoadAppFromAsar enabled, GrantFileProtocolExtraPrivileges disabled.

## 5. Known limitations
- Unsigned build; no installer or auto-update yet (Phase 8).
- No Copilot integration, conversations or agents yet (Phase 2+). The composer keeps drafts but cannot send; this is stated in the UI.
- Upcoming areas in the sidebar are disabled entries labelled with their phase.
- Light theme tokens exist but there is no theme switch yet.

## 6. Next: Phase 2 — Copilot integration
Spike the `copilot-sdk` launch mode (ADR-013), authentication status, sessions, streaming into conversations, cancellation, and conversation persistence. Re-check the Copilot SDK and MXC builds on the GNU target first (the Phase 0 check was aborted by a full disk).
