# Sandbox Design Specification

## 1. Goal
Provide isolated execution environments for agent tasks on Windows. Prevent unintended access to unrelated host files, credentials, projects, and processes.

## 2. Important distinction
Git worktrees support parallel Git workflows but do not provide OS-level security isolation. A working directory restriction is not a sandbox.

## 3. Required abstraction
Define a provider-neutral sandbox interface with operations conceptually equivalent to:
- Create environment.
- Configure filesystem mounts/permissions.
- Configure process execution.
- Configure environment variables.
- Configure network policy.
- Configure resource limits.
- Start process.
- Inspect status.
- Collect outputs.
- Cancel/terminate.
- Destroy environment.

Define typed errors and capability discovery. A provider must declare what it can and cannot enforce.

## 4. Isolation dimensions
- Filesystem: only explicitly granted paths.
- Process: controlled process tree and termination.
- Network: deny by default; explicit destinations when supported.
- Credentials: no ambient host credentials; scoped injection only when required.
- Resources: execution timeout and resource limits where supported.
- Project: no cross-project mounts or context.
- Temporary data: isolated and cleaned up.

## 5. Windows investigation
During Phase 0, compare viable Windows isolation mechanisms and document:
- Windows Sandbox.
- AppContainer / restricted tokens.
- Job Objects.
- Hyper-V based isolation.
- Container options where supported.
- Dedicated VM approaches.
- Third-party sandbox runtimes if justified.

Assess Windows edition requirements, availability, performance, developer experience, network controls, filesystem guarantees, and operational complexity.

Do not select a technology solely because it is familiar. Validate its actual security properties and compatibility with the target Windows versions.

## 6. Safe fallback
If a secure sandbox is unavailable, the application must:
- Disable unsafe autonomous execution, or
- Restrict the feature to explicitly approved, clearly disclosed limited execution.

Never silently downgrade to unrestricted host execution.

## 7. Git workflow
A task may receive its own worktree for branch isolation. The worktree must be mounted into the sandbox with only the required permissions. Integration into the primary project branch is a separate runtime-controlled operation.

## 8. Acceptance tests
- Read outside allowed roots is denied.
- Write outside allowed roots is denied.
- Symlink/path traversal attempts are denied.
- Another project's files are inaccessible.
- Child processes are terminated on cancellation.
- Network policy is enforced or accurately reported unsupported.
- Temporary environment is cleaned after completion.
- Failure to initialize isolation prevents unsafe execution.
