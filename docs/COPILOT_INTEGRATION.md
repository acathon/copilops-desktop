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
| Item | Result | Source URL | Verified date |
|---|---|---|---|
| CLI installation | Pending | Pending | Pending |
| SDK interface | Pending | Pending | Pending |
| Authentication | Pending | Pending | Pending |
| Streaming | Pending | Pending | Pending |
| Model discovery | Pending | Pending | Pending |
| Tool events | Pending | Pending | Pending |
| MCP | Pending | Pending | Pending |
| Custom agents | Pending | Pending | Pending |
| Delegation | Pending | Pending | Pending |
| Cancellation | Pending | Pending | Pending |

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
