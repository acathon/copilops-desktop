# Desktop / Runtime IPC Protocol

## 1. Purpose
Define a versioned, typed contract between the WinUI/WebView2 frontend and the Rust runtime.

## 2. Transport
During Phase 0, evaluate secure local IPC options appropriate for Windows. Prefer a transport that supports request/response and streaming events without exposing an unauthenticated network listener.

Document the selected transport, authentication/ownership assumptions, and message framing.

## 3. Envelope
Every request should include:
- `protocol_version`
- `request_id`
- `command`
- `payload`

Every response should include:
- `protocol_version`
- `request_id`
- `ok`
- `result` or structured `error`

Every event should include:
- `protocol_version`
- `event_id`
- `event_type`
- `occurred_at`
- `project_id` when applicable
- `conversation_id` when applicable
- `execution_id` when applicable
- `payload`

Use typed schemas. The following are conceptual examples, not final serialization commitments.

## 4. Initial commands
- `app.get_status`
- `project.list`
- `project.open`
- `project.create`
- `project.close`
- `conversation.create`
- `conversation.list`
- `conversation.get`
- `conversation.send_message`
- `conversation.cancel`
- `task.list`
- `task.create`
- `task.transition`
- `agent.list`
- `agent.get_execution`
- `execution.cancel`
- `approval.list`
- `approval.decide`
- `integration.list`
- `integration.enable`
- `integration.disable`

## 5. Initial events
- `runtime.status_changed`
- `conversation.message_delta`
- `conversation.message_completed`
- `execution.created`
- `execution.status_changed`
- `agent.started`
- `agent.delegated`
- `agent.completed`
- `agent.failed`
- `tool.authorization_requested`
- `tool.started`
- `tool.completed`
- `approval.requested`
- `approval.decided`
- `task.updated`
- `validation.started`
- `validation.completed`

## 6. Protocol requirements
- Validate all payloads.
- Reject unknown protocol versions with a structured error.
- Use correlation IDs.
- Support cancellation.
- Support reconnect and event resynchronization.
- Avoid duplicate side effects on request retries.
- Redact secrets.
- Apply project authorization in the runtime, not the frontend.
- Do not accept arbitrary executable command strings as privileged IPC commands.

## 7. Error shape
Errors should include:
- Stable error code.
- Human-readable message.
- Retryability.
- Optional safe diagnostic reference.
- Optional field validation details.

Do not expose stack traces or secrets to the UI by default.

## 8. Contract tests
Maintain shared protocol fixtures and test:
- Valid request/response.
- Invalid payload.
- Unsupported version.
- Duplicate request.
- Cancelled request.
- Disconnected client.
- Event ordering and resynchronization.
- Unauthorized project access.
