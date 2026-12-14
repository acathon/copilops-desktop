# GitHub Copilot CLI / SDK Integration

## 1. Purpose
Integrate GitHub Copilot as the initial agent execution provider while keeping the rest of CopilOps Desktop provider-neutral.

## 2. Verification requirement
Before coding, consult current official GitHub documentation and verify:
- CLI installation and supported platforms.
- SDK availability and language support.
- Authentication flow and account requirements.
- Session lifecycle.
- Streaming event model.
- Model discovery and selection.
- Tool and MCP support.
- Custom agents and delegation capabilities.
- Hooks/lifecycle callbacks.
- Cancellation and process behavior.
- Licensing and product restrictions.

Record documentation URLs, access date, and verified capabilities below. Do not rely on memory or unofficial assumptions for implementation contracts.

## 3. Adapter boundary
Create a `CopilotProvider` adapter behind internal interfaces.

The rest of CopilOps Desktop should depend on normalized domain types, not provider SDK classes or raw CLI output.

Responsibilities:
- Detect/install prerequisite guidance (do not silently install software).
- Check CLI/SDK availability and version.
- Integrate supported authentication.
- Create and manage sessions.
- Send prompts.
- Stream normalized events.
- Cancel sessions.
- Surface errors and capabilities.
- Collect provider metadata without leaking secrets.

## 4. Capability registry
At runtime, expose only verified capabilities:
- `streaming`
- `session_resume`
- `model_discovery`
- `model_selection`
- `tool_events`
- `mcp`
- `custom_agents`
- `delegation`
- `lifecycle_hooks`
- `cancellation`

A capability is enabled only when confirmed for the installed provider version and account context.

## 5. Normalized events
Map provider events into internal events such as:
- ProviderSessionStarted
- AssistantMessageDelta
- AssistantMessageCompleted
- ToolCallProposed
- ToolCallStarted
- ToolCallCompleted
- AgentDelegationObserved
- ProviderError
- ProviderSessionCompleted

Keep raw provider payloads only when useful for diagnostics and safe to retain. Redact sensitive data.

## 6. Authentication
- Prefer official supported authentication.
- Do not ask users to paste tokens into chat.
- Do not scrape credentials from other applications.
- Do not persist secrets in plaintext.
- Clearly explain missing authentication and recovery steps.

## 7. Unknown or unsupported behavior
If a feature is not supported by the verified provider interface:
- Do not fake it.
- Mark it unavailable.
- Provide an alternative if possible.
- Keep the adapter interface extensible.

## 8. Verification record
Verified 2026-12-14 against Copilot CLI 1.0.114 installed at `%LOCALAPPDATA%\GitHubCopilotCLI\copilot.exe` (Authenticode: "GitHub, Inc.", valid) and the sources below.

Sources:
- [S1] Local `copilot --help`, `copilot help acp|permissions|sandbox` (CLI 1.0.114).
- [S2] https://github.blog/changelog/2026-06-02-copilot-sdk-is-now-generally-available/ (2026-06-02)
- [S3] https://raw.githubusercontent.com/github/copilot-sdk/HEAD/README.md
- [S4] `copilot-sdk` 2.0.12 crate README (crates.io, published 2026-12-11; bundles runtime 1.0.125)
- [S5] https://docs.github.com/en/copilot/how-tos/copilot-sdk/troubleshooting/compatibility
- [S6] https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server
- [S7] https://agentclientprotocol.com/protocol/overview (+ tool-calls, file-system, terminals pages)

| Item | Result | Source | Verified |
|---|---|---|---|
| CLI installation | Standalone signed `copilot.exe`; `copilot update`; `copilot login`. A non-GitHub `copilot.exe` shim precedes it on `PATH` on the dev machine, so resolve by explicit path and verify the signature. | S1 | 2026-12-14 |
| SDK interface | Official SDK GA in six languages including Rust. Crate `copilot-sdk` (MIT). `github-copilot-sdk` 1.0.35 is deprecated in favour of `copilot-sdk`. The README says the SDK is becoming the "Microsoft Copilot SDK" (package names in flux). JSON-RPC to an agent runtime; in-process by default, or spawned stdio/TCP, or `Client::from_streams` over caller-supplied streams. | S2, S3, S4 | 2026-12-14 |
| Authentication | Logged-in CLI user, OAuth GitHub App token, `COPILOT_GITHUB_TOKEN`/`GH_TOKEN`/`GITHUB_TOKEN`, per-session `GitHubTokenProvider`, or BYOK. Copilot subscription required unless BYOK; usage billed like the CLI. | S3, S4 | 2026-12-14 |
| Streaming | `events.streaming = true` → `assistant.message_delta`, `assistant.reasoning_delta`, final `assistant.message`; `session.subscribe()`. | S4 | 2026-12-14 |
| Model discovery | `listModels()` (capabilities, billing, policy); per-session `model`; `setModel`; reasoning effort. | S5 | 2026-12-14 |
| Tool events | `PreToolUse` (can deny with reason or modify args), `PostToolUse`, `PostToolUseFailure`, `tool.execution_progress`; tool-call IDs correlate hooks and events. | S4 | 2026-12-14 |
| Permissions | `PermissionHandler` per session; deny-by-default without a handler; `approve_once`/`reject`; managed-policy marker `managed_approval_required`. CLI interactive mode auto-runs commands it deems read-only, so CLI prompts alone are not an authorization boundary. | S1, S4, S5 | 2026-12-14 |
| Host tools | `Tool::new(...).with_handler(...)` registered per session; executed in the host process. Built-ins restricted via `available_tools`/`excluded_tools`. | S4 | 2026-12-14 |
| MCP | `mcpServers` config (stdio and HTTP/SSE); runtime tool name `<server>-<tool>`. | S4, S5 | 2026-12-14 |
| Custom agents | `customAgents` / `agents.definitions[]` with per-agent tool lists; `SubagentStart`/`SubagentStop` hooks. | S4, S5 | 2026-12-14 |
| Delegation | Provider-managed subagents observable through hooks (`agent_id`, `parent_agent_id`); fleet mode is experimental. CopilOps-managed delegation (separate sessions) remains the default for isolation. | S4, S5 | 2026-12-14 |
| Cancellation | `abort()`; `client.stop()` (graceful, bounded), `force_stop()`; spawned children join a kill-on-close Job Object on Windows. | S4, S5 | 2026-12-14 |
| Protocol versioning | SDK negotiates the protocol at startup (compatibility page: SDK v2–v3 vs CLI v3; README mentions protocol 4; conflicting, so pin versions and test). | S3, S5 | 2026-12-14 |
| ACP | `copilot --acp` (stdio NDJSON or `--port`), public preview. Valid fallback adapter; not chosen as primary. | S1, S6, S7 | 2026-12-14 |
| Built-in sandbox | CLI `--sandbox` uses MXC (Windows: ProcessContainer). Off by default. CopilOps applies its own sandbox regardless. | S1 | 2026-12-14 |

### 8.1 Chosen integration (ADR-013, proposed)
1. The Rust runtime depends on `copilot-sdk` with `default-features = false` (external streams) or `features = ["runtime"]` (spawned process), pinned to an exact version. In-process mode is not used.
2. CopilOps launches the Copilot runtime itself, inside the project's sandbox, with `base_directory` and working directory scoped to the project, so session state of different projects never mixes.
3. Every session installs a CopilOps `PermissionHandler` and `SessionHooks` that forward to the harness. Unknown tools are denied.
4. Built-in shell/write tools are excluded or restricted; effectful operations are offered as CopilOps tools (`Tool::with_handler`) executed by Rust under policy.
5. Provider events are normalized into the events in §5 and persisted.
6. Execution mode (Phase 3 shell): each message is sent with `MessageOptions::with_agent_mode` — `ask` maps to `AgentMode::Interactive`, `plan` to `AgentMode::Plan`. `Autopilot` and `Shell` are not offered: tools stay denied until the harness exists, so those modes could not do what they promise.
7. Work conversations have no project; their sessions use an empty CopilOps-owned working directory (`<data dir>\work`) so no repository instructions or files are picked up.
8. Attachments are not passed as SDK `Attachment::File` paths (the CLI would read them itself). The runtime reads the user-picked project files after its own checks and appends them to the prompt text, so the decision about what leaves the project stays in Rust.

### 8.2 Open questions
- Exact launch command for an externally spawned Copilot runtime (`from_streams`) versus a launcher shim through `SpawnedProcessOptions`: Phase 2 spike.
- Redistribution terms for the bundled Copilot runtime: unverified, so use the installed CLI until confirmed.
- Whether `PreToolUse` fires for every built-in tool including read-only shell commands (expected from the hook design; must be proven by a test that denies a read-only command).

## 9. Test requirements
- Missing CLI.
- Unsupported CLI version.
- Unauthenticated account.
- Session creation failure.
- Streaming disconnect.
- Provider process crash.
- Cancellation.
- Unsupported model.
- Tool event normalization.
- Secret redaction.
