# Testing Strategy

## 1. Principles
- Test security boundaries before adding autonomous capabilities.
- Unit test deterministic business logic.
- Integration test process, provider, persistence, and sandbox boundaries.
- Use mocks for provider-independent CI.
- Maintain a separate opt-in suite for real authenticated Copilot integration.
- Test failure and recovery paths, not only happy paths.

## 2. Rust unit tests
- Policy evaluation.
- Scope validation.
- Path normalization and traversal defense.
- Task transitions.
- Dependency scheduling.
- Concurrency limits.
- Delegation depth and child limits.
- Execution state transitions.
- Cancellation propagation.
- Redaction.
- Persistence repositories.

## 3. Integration tests
- SQLite migrations and recovery.
- IPC request/response and streaming.
- Copilot adapter with a fake provider.
- Real Copilot smoke test when credentials are available.
- Process lifecycle and orphan cleanup.
- Sandbox create/execute/destroy.
- Approval race conditions.
- Cross-project isolation.

## 4. Frontend tests
Tools: Vitest + Testing Library for React components and hooks; Playwright in Electron mode (`_electron.launch`) for end-to-end tests against a built app with a fake provider.
- Navigation and project switching.
- Conversation streaming.
- Reconnect state.
- Agent Dashboard hierarchy.
- Task board transitions.
- Approval decisions.
- Optional editor open/close.
- Error and empty states.
- Keyboard accessibility.

## 4.1 Electron shell security tests
Run on every build: the checks in `ELECTRON_SECURITY.md` §12 (no Node globals in the renderer, navigation and `window.open` blocked, IPC sender validation, CSP present, `app://` traversal blocked, packaged fuses read back, runtime spawned with a sanitized environment and no listening sockets).

## 4.2 Headless runtime tests
The runtime binary is exercised over stdio by Rust integration tests and by a TypeScript protocol test harness, without Electron, using the shared fixtures in `API_PROTOCOL.md` §10.

## 5. End-to-end acceptance workflow
1. Create two projects with separate repositories.
2. Open both in one application window.
3. Create a Code session in Project A.
4. Ask Supervisor to implement a feature.
5. Review the proposed plan.
6. Approve task creation.
7. Start two independent agents.
8. Observe contextual activity and Agent Dashboard.
9. Attempt an out-of-scope file operation and verify denial.
10. Request a sensitive operation and approve it once.
11. Verify the approval does not authorize a different operation.
12. Run tests and review diffs.
13. Confirm Project A agents cannot read Project B files.
14. Restart the runtime during a controlled execution and verify safe recovery.

## 6. Performance tests
Measure:
- Cold startup.
- Idle memory.
- UI responsiveness during streaming.
- Event throughput.
- SQLite query latency.
- Agent concurrency overhead.
- Sandbox startup and teardown.

Do not set arbitrary performance claims before measuring baseline hardware.

## 7. Release gate
A milestone is not complete until:
- Build succeeds.
- Relevant tests pass.
- Security-sensitive tests pass.
- Known failures are documented.
- User-visible flows work.
- Documentation matches implementation.
