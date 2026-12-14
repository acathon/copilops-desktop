# Electron Security Architecture

Applies to the Electron shell (main, preload, renderer). The Rust runtime's harness and sandbox are specified in `HARNESS_SECURITY.md` and `SANDBOX_DESIGN.md`. Baseline: Electron's official security checklist (<https://github.com/electron/electron/blob/main/docs/tutorial/security.md>, read 2026-12-14) and fuses guide (<https://github.com/electron/electron/blob/main/docs/tutorial/fuses.md>).

## 1. Threat model for the shell
The renderer displays untrusted content: model output, repository files, diffs, tool output, MCP responses, extension content. Assume an attacker can get arbitrary HTML/Markdown in front of the renderer and may find a renderer bug. Goals:
- A compromised renderer cannot run code on the host, read files, reach the network, or call the runtime outside the allowlisted protocol.
- A compromised renderer cannot silently approve a high-risk operation (§8).
- A local attacker cannot re-purpose the signed app binary as a Node interpreter or inject code via environment variables, CLI flags or a modified `app.asar` (§6).

## 2. BrowserWindow configuration (every window)
```ts
webPreferences: {
  contextIsolation: true,        // default; asserted in tests
  sandbox: true,                 // default; asserted in tests
  nodeIntegration: false,
  nodeIntegrationInWorker: false,
  nodeIntegrationInSubFrames: false,
  webSecurity: true,
  allowRunningInsecureContent: false,
  webviewTag: false,
  experimentalFeatures: false,
  spellcheck: true,
  preload: <absolute path inside app.asar>,
}
```
No `<webview>`, no `BrowserView` with remote content, no `remote` module. Any future embedded browser surface needs its own ADR.

## 3. Content loading
- Production UI is served only from a privileged custom scheme `app://copilops/` registered with `protocol.handle`, mapped to the bundled renderer directory. The handler normalizes paths, rejects `..`, absolute paths, alternate data streams and anything outside the bundle, and returns 404 otherwise. No `file://` loading.
- Development builds may load the Vite dev server on `http://localhost:<port>` only when `app.isPackaged === false`.
- Navigation lock: `will-navigate`, `will-redirect` and `will-attach-webview` are prevented for anything other than the app origin. `setWindowOpenHandler` returns `deny` for everything; links the user clicks are opened with `shell.openExternal` only for `https:` URLs, after a confirmation that shows the full URL.

## 4. Content Security Policy
Set by response headers from the `app://` handler (and `webRequest.onHeadersReceived` as backstop):
```
default-src 'none';
script-src 'self';
style-src 'self';
img-src 'self' data: blob:;
font-src 'self';
connect-src 'none';
worker-src 'self' blob:;
frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none';
frame-ancestors 'none';
```
- `connect-src 'none'`: the renderer makes no network requests. All data comes through `window.copilops`.
- No `unsafe-eval`, no `unsafe-inline` scripts. If a dependency (e.g. the code editor or a CSS-in-JS library) needs a relaxation, it must be justified in an ADR and scoped (nonce or hash), never blanket.
- Dev builds add `connect-src ws://localhost:<port>` for HMR only.

## 5. Permissions and web features
- `session.setPermissionRequestHandler` and `setPermissionCheckHandler`: deny everything by default. Allowlist only what a feature needs (e.g. `clipboard-sanitized-write`), and only for the app origin.
- `setDevicePermissionHandler`: deny (no USB/HID/serial).
- `will-download`: deny unless initiated by an explicit main-process save dialog.
- DevTools are disabled in packaged builds unless a signed debug flag file is present in the user's config directory.

## 6. Fuses and binary integrity (flipped at package time with `@electron/fuses`)
| Fuse | Setting | Reason |
|---|---|---|
| `RunAsNode` | off | Signed binary must not run as a Node interpreter (`ELECTRON_RUN_AS_NODE`). |
| `EnableNodeOptionsEnvironmentVariable` | off | Block `NODE_OPTIONS` / `NODE_EXTRA_CA_CERTS` injection. |
| `EnableNodeCliInspectArguments` | off | Block `--inspect` attach. |
| `EnableEmbeddedAsarIntegrityValidation` | on | Validate `app.asar` contents at load (Windows + macOS). |
| `OnlyLoadAppFromAsar` | on | Required with integrity validation; no loose-file override. |
| `GrantFileProtocolExtraPrivileges` | off | We never serve from `file://`. |
| `EnableCookieEncryption` | on | Defence in depth; the app sets no auth cookies. |

A CI step reads back the fuses of the packaged binary and fails the build on drift. The Electron executable, `copilops-runtime.exe` and the installer are Authenticode-signed.

## 7. IPC boundary (renderer ⇄ main)
- Exactly two channels: `copilops:request` (`ipcMain.handle`) and `copilops:event` (main → renderer). Shell-only helpers use separate fixed channels (`copilops:window`, `copilops:open-external`).
- Every handler validates `event.senderFrame`: it must exist, be the top-level frame, and have the app origin. Otherwise the message is dropped and logged.
- Main validates the envelope (`protocol_version`, `request_id`, `command`, `payload` object), enforces a size limit (1 MiB default) and checks `command` against a static allowlist generated from the protocol crate. Payload semantics are validated by the runtime, which is authoritative.
- The preload API is the only bridge. It exposes functions, never Electron objects, and copies data (structured clone) across the context boundary.
- The renderer never receives secrets, tokens, raw provider payloads or absolute paths outside the active project.

## 8. Approvals and renderer compromise
Approval decisions travel from UI to runtime, so a compromised renderer could try to forge them. Mitigations:
- The runtime binds each approval to an approval ID plus a hash of the exact operation and arguments; a decision for any other operation is rejected.
- Approvals expire, are single-use (allow-once) and are audited with their origin.
- **High-risk** approvals (remote push, merge, dependency install, network grants, policy changes) are confirmed through a native dialog owned by the main process (`dialog.showMessageBox`), which renders the runtime's description of the operation, not renderer-supplied text.

## 9. Rendering untrusted content
- Markdown is rendered with raw HTML disabled; links are rewritten to go through the open-external flow; images only from `data:`/`blob:` produced by the app.
- Code and diffs are rendered as text with syntax highlighting; never `dangerouslySetInnerHTML` with unsanitized content. Where HTML is unavoidable, it is sanitized with DOMPurify using a strict allowlist.
- Model output can never trigger IPC calls by itself; every action requires a user gesture in UI code we control.

## 10. Runtime sidecar launch
- Spawned by main with `child_process.spawn` using the absolute path inside the install directory; `shell: false`; explicit, minimal environment (no inherited `NODE_OPTIONS`, `ELECTRON_*`, or credential variables); `windowsHide: true`.
- Before spawning, main verifies the binary's Authenticode signature matches the app's publisher (packaged builds; enabled with code signing in Phase 8 — until then the binary is resolved only by absolute path inside the install directory).
- The pipe is private to the parent; the runtime opens **no** network listener. It accepts exactly one client (its stdio) and requires the `app.handshake` exchange first.
- The Phase 0 machine audit found a non-GitHub `copilot.exe` shim first on `PATH`. This is why binaries (runtime, Copilot runtime, tools) are always resolved by explicit, verified path.

## 11. Updates and supply chain
- Stay on a supported Electron major and ship security patch releases promptly (pinned: Electron 45.x as of 2026-12-14).
- Lockfile committed; dependency updates reviewed; `pnpm audit` and `cargo audit`/`cargo deny` in CI.
- Auto-update only over HTTPS from a signed feed, verifying the installer signature before applying.

## 12. Security acceptance tests (shell)
- Renderer: `typeof require`, `typeof process` and `window.copilops` shape match expectations; no Node globals.
- Navigation to an external origin and `window.open` are blocked.
- IPC from a non-app origin or a subframe is rejected.
- CSP header present on every `app://` response; an inline script is blocked.
- Path traversal on `app://` returns 404.
- Packaged build: fuses read back as specified; `ELECTRON_RUN_AS_NODE=1` does not start Node.
- Runtime spawned with a sanitized environment; no listening sockets owned by the runtime.
