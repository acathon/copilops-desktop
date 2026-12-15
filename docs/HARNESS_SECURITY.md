# Harness Security and Policy Specification

## 1. Security objective
Allow useful agent work while preventing agents, tools, integrations, or untrusted project content from gaining unauthorized access to the host or other projects.

## 2. Trust boundaries
Treat as untrusted:
- Model output.
- Agent-generated plans.
- Repository files and instructions.
- Skills and imported prompts.
- MCP server responses.
- Extension-provided content.
- Tool arguments.
- External command output.

Trusted enforcement components:
- Rust policy engine.
- OS security primitives configured by the runtime.
- Credential broker.
- Audit and approval service.

## 3. Four enforcement layers

### Agent policy
Defines role, task scope, allowed tools, and expected output. This is guidance, not a security boundary.

### Tool authorization
Every tool request is checked for:
- Identity and execution ownership.
- Project and task scope.
- Tool allowlist.
- Argument schema.
- Filesystem target.
- Network destination.
- Risk category.
- Approval requirement.

### Execution isolation
Enforce filesystem, process, network, and resource boundaries using OS mechanisms or a dedicated sandbox provider. A Git worktree or current working directory is not sufficient.

### Quality gates
Run configured build, test, lint, static analysis, security checks, and human review before accepting results.

## 4. Initial default policy
- Read assigned project files: allow.
- Inspect Git status/diff: allow.
- Edit assigned files: allow.
- Run explicitly approved tests/build commands: allow.
- Install dependencies: approval.
- Delete files: approval.
- Write outside assigned scope: deny.
- Access unrelated project: deny.
- Read secrets/credentials: deny.
- Arbitrary network access: deny.
- Push to remote: approval.
- Merge: approval.
- Change host/system configuration: deny.

Unknown operations default to deny or require explicit user configuration.

### 4.1 Implemented so far (Phase 3)
| Rule | Enforcement |
|---|---|
| Only CopilOps tools | SDK tool allowlist, deny-by-default pre-tool hook, unknown names refused and audited by the runtime |
| Stay inside the project | Relative paths only; `..`, drive letters, alternate data streams, device names and `.git` refused; the canonical target must be under the canonical project folder (defeats links) |
| No likely secrets | `.env*`, key and certificate files, SSH/cloud credential folders refused to agents, also in search results |
| Edits need approval | Allow-once, bound to an operation hash; file hash re-checked before an atomic write; stop, timeout and restart cancel |
| Record everything | `execution`, `tool_invocation`, `approval`, append-only `audit_event`; file contents are never copied into audit arguments |
| Commands | Not offered to agents. The terminal runs only what the user types |

Known limits: secret detection is by file name, so a credential pasted into a normal source file is readable. A file could be swapped for a link between the path check and the write by another process running as the user.

## 5. Approval record
Store:
- Approval ID.
- Project ID.
- Execution ID.
- Requesting agent.
- Tool and operation.
- Validated arguments or redacted representation.
- Reason.
- Risk classification.
- Created timestamp.
- Decision.
- Deciding user identity/local profile.
- Decision timestamp.
- Scope and expiry.

Allow-once must be bound to the specific operation and arguments. It must not create permanent permission.

## 6. Credential handling
- Never store secrets in plaintext SQLite.
- Use Windows-supported secure credential storage.
- Expose only narrowly scoped credentials to a process that requires them.
- Redact secrets from logs and model-visible output.
- Do not pass unrelated project credentials into an execution.
- Support revocation and rotation.

## 7. Audit
Record security-relevant events:
- Authorization decisions.
- Approval requests and decisions.
- Tool starts and outcomes.
- Sandbox creation and teardown.
- Credential access grants.
- Policy changes.
- Project scope changes.
- Remote Git operations.

Audit records should be append-oriented and protected from ordinary agent modification.

## 8. Threat model
At minimum assess:
- Prompt injection in repository files.
- Malicious MCP server.
- Malicious or compromised extension.
- Path traversal and symlink escapes.
- Command injection.
- Credential exfiltration.
- Cross-project data access.
- Process escape.
- Network exfiltration.
- Resource exhaustion.
- Race conditions in approval flows.
- UI/runtime impersonation or IPC abuse.
- Crash recovery replay of dangerous operations.

## 9. Security acceptance criteria
- Agent cannot modify policy.
- Agent cannot access another project.
- Tool calls outside scope are denied.
- Approval is required for configured sensitive actions.
- Allow-once is operation-scoped.
- Secrets do not appear in logs or prompts.
- Sandbox teardown removes temporary resources.
- Security decisions are auditable.
