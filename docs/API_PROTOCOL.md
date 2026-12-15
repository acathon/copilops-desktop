# Desktop / Runtime IPC Protocol

## 1. Purpose
Define a versioned, typed contract between the Electron UI and the Rust runtime. The same contract is used by integration tests and a headless harness, so the runtime never depends on Electron.

## 2. Transport (decided in ADR-012, pending approval)

```text
Renderer ──(1) Electron IPC──► Main ──(2) child stdio──► copilops-runtime
```

**(1) Renderer ⇄ main.** `ipcRenderer.invoke('copilops:request', envelope)` for requests; `webContents.send('copilops:event', event)` for events. Exposed only through the preload `window.copilops` API. Main validates sender origin, envelope shape, size and command allowlist (`ELECTRON_SECURITY.md` §7) and relays without interpreting payloads.

**(2) Main ⇄ runtime.** JSON-RPC 2.0 over the runtime's stdin/stdout, newline-delimited JSON (one UTF-8 JSON object per line; JSON escaping guarantees no raw newlines inside a message). Max message size 8 MiB; larger artifacts are passed by reference (artifact ID), never inline. Runtime logs go to stderr and log files, never stdout.

Why: anonymous pipes are private to the parent process, need no port, no named-pipe ACLs and no authentication secret, and they die with the parent. Rejected alternatives: localhost HTTP/WebSocket (an unauthenticated network listener reachable by every local process); named pipes (squatting/ACL complexity for no benefit with a single client); a Node native addon via napi-rs (couples the runtime to Electron's process and ABI, so a runtime crash kills the shell, and the runtime could not run headless).

## 3. Envelope

The CopilOps envelope is carried as JSON-RPC: `method` = command, `params` = `{ protocol_version, payload }`, `id` = `request_id`.

Request:
```json
{"jsonrpc":"2.0","id":"01JF…","method":"project.create","params":{"protocol_version":1,"payload":{"name":"Demo","repository_path":"C:\\src\\demo"}}}
```
Success response: `{"jsonrpc":"2.0","id":"01JF…","result":{…}}`

Error response: `{"jsonrpc":"2.0","id":"01JF…","error":{"code":-32010,"message":"Project not found","data":{"error_code":"project.not_found","retryable":false,"diagnostic_ref":"d-7f3a","fields":[]}}}`

Event (JSON-RPC notification, runtime → client):
```json
{"jsonrpc":"2.0","method":"event","params":{"protocol_version":1,"event_id":"01JF…","seq":1042,"event_type":"execution.status_changed","occurred_at":"2026-12-14T10:00:00Z","project_id":"…","conversation_id":null,"execution_id":"…","payload":{…}}}
```

- `request_id` / `event_id`: UUIDv7 strings.
- `seq`: per-runtime-database monotonic sequence for persisted events; used for resynchronization.
- Timestamps: RFC 3339 UTC.
- `protocol_version`: integer, bumped only on breaking changes. Additive fields do not bump it; clients ignore unknown fields.

## 4. Handshake and lifecycle
1. Main spawns the runtime and sends `app.handshake {protocol_versions:[1], client:"electron-main", client_version, nonce}`.
2. Runtime replies with the selected version, runtime version, capabilities, and the nonce. Any other command before a successful handshake is rejected.
3. `app.shutdown` requests graceful shutdown (bounded wait, then the Job Object is closed).
4. On reconnect, the client calls `events.resync {after_seq}`; the runtime replays persisted events after that sequence, then streams live events. Ephemeral events (e.g. message deltas) are not replayed; the client refetches the affected conversation instead.

## 5. Commands
Phase 1 (implemented): `app.handshake`, `app.get_status`, `app.shutdown`, `events.resync`, `project.list`, `project.create`, `project.get`, `settings.get`, `settings.set`. `app.handshake` and `app.shutdown` are reserved for the Electron main process; the renderer allowlist excludes them. Open project tabs are UI state persisted with `settings.set`, so no `project.open`/`project.close` commands exist.

Phase 2 (implemented): `copilot.get_status`, `copilot.sign_in`, `conversation.create`, `conversation.list`, `conversation.get`, `conversation.send_message`, `conversation.cancel`.

Phase 3 shell (implemented):
- `project.set_pinned {project_id, pinned}` → `{project}`; `Project.pinned` reports it.
- `conversation.create {project_id?}`: with a project it creates a Code conversation; without one a Work conversation (`session_type: "work"`, `project_id: null`). Work conversations run in an empty CopilOps-owned folder (`<data dir>\work`), never in a project.
- `conversation.list {project_id?, session_type?, limit?}`: filters are optional; `limit` defaults to 200 (max 500), most recently updated first.
- `conversation.send_message {conversation_id, content, model?, execution_mode?, attachments?}`: `execution_mode` is `ask` (default) or `plan`. `attachments` are absolute paths of files the user picked; the runtime accepts them only in Code conversations, resolves each path (following links) and refuses anything outside the project folder, not a regular file, larger than 256 KB, not UTF-8 text, or more than 5 files. The runtime reads the files itself and appends them to the prompt; the stored message keeps the text as typed plus `attachments` (paths relative to the project) and `execution_mode`.

Phase 3 workbench (implemented), all scoped to one project and confined to its folder by the runtime:
- `approval.list {project_id?, status?}`, `approval.decide {approval_id, decision: approve|reject}`. A decision covers that one operation; deciding twice fails with `approval.not_pending`.
- `git.status {project_id}`, `git.diff {project_id, path?, staged?}` (read-only; no fsmonitor, external diff or textconv).
- `file.list {project_id, path?}`, `file.read`, `file.write {…, expected_sha256?}` (the user's own edits; a stale hash fails with `file.changed`; paths outside the project fail with `policy.path_denied`).
- `terminal.run {project_id, command}`, `terminal.cancel {run_id}`: the user's own PowerShell commands. Agents cannot reach this service.

Phase 4 (implemented):
- `agent.list`: agent definitions with the tools the runtime allows each.
- `task.list {project_id?}`, `task.create {project_id, title, description?, agent_id, acceptance_criteria?, depends_on?, start?}`, `task.start {task_id}` (also retries failed and cancelled tasks), `task.cancel {task_id}`.
- `execution.list {project_id?, limit?}`: recent agent runs with parent, status, duration and tool calls.
- `conversation.cancel` also cancels the unfinished tasks that conversation delegated.
- `conversation.list` leaves out agents' working conversations (`task_id` set); `conversation.get` opens them.
- Global setting `orchestration.max_concurrent` (1-8).

Later phases: `integration.list`, `integration.enable`, `integration.disable`, `request.cancel`.

## 6. Events
Phase 1 (implemented): `project.created` (persisted), `setting.changed` (ephemeral), `runtime.status_changed` (ephemeral).

Phase 2 (implemented): `conversation.created` and `conversation.message_added` (persisted); `conversation.turn_started`, `conversation.message_delta`, `conversation.turn_finished` and `copilot.status_changed` (ephemeral).

Phase 3 (implemented): `project.updated`, `approval.requested`, `approval.decided` (persisted); `conversation.tool_activity`, `project.files_changed`, `terminal.output`, `terminal.exited` (ephemeral). Tool activity is also stored with the assistant message.

Planned: `runtime.status_changed`, `conversation.message_delta` (ephemeral), `conversation.message_completed`, `execution.created`, `execution.status_changed`, `agent.started`, `agent.delegated`, `agent.completed`, `agent.failed`, `tool.authorization_requested`, `tool.started`, `tool.completed`, `approval.requested`, `approval.decided`, `task.updated`, `validation.started`, `validation.completed`.

Main also emits shell-local events to the renderer: `runtime.disconnected`, `runtime.reconnected`.

Phase 4 (implemented): `task.updated` (persisted), `execution.updated` (ephemeral).

## 7. Schemas and code generation
- Source of truth: Rust types in `crates/copilops-protocol` (serde + schemars).
- Build step exports JSON Schema; TypeScript types and the main-process command allowlist are generated from it into `packages/protocol`.
- CI fails if generated files are stale.

## 8. Protocol requirements
- Validate all payloads in the runtime (authoritative); main validates only envelope shape, size and allowlist.
- Reject unknown protocol versions with a structured error.
- Correlate everything by `request_id`; propagate it into runtime logs and audit records.
- Cancellation: `request.cancel {request_id}` for in-flight requests; `execution.cancel` for executions.
- Idempotency: mutating commands accept an optional `idempotency_key`; the runtime returns the original result for a repeated key.
- Redact secrets in all payloads and errors.
- Apply project authorization in the runtime, never in the UI or main.
- No command accepts an arbitrary executable command string as a privileged operation.

## 9. Error shape
`error.data` carries: stable `error_code` (dotted string), `retryable` (bool), optional `diagnostic_ref` (opaque ID resolvable in local logs), optional `fields` (validation details). JSON-RPC `code` uses the reserved range for transport errors and `-32000…-32099` for CopilOps errors. No stack traces or secrets reach the UI.

## 10. Contract tests
Shared fixtures in `crates/copilops-protocol/fixtures`, run against the runtime binary from Rust tests and from TypeScript tests:
- Valid request/response; invalid payload; unsupported version; unknown command; oversized message.
- Command before handshake rejected.
- Duplicate request with the same idempotency key.
- Cancelled request.
- Client disconnect and `events.resync` ordering.
- Unauthorized project access.
