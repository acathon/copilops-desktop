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

### 5.1 Phase 0 comparison (2026-12-14)
Dev machine: Windows 11 Enterprise 25H2, build 26200.10251, hypervisor present, 32 GB RAM; Windows Sandbox installed (`wsb` CLI responds).

| Option | Filesystem | Network | Process tree | Edition / build needs | Fit |
|---|---|---|---|---|---|
| **MXC `processcontainer`** (`mxc-sdk` 1.2.0, MIT, Rust, embeddable) | Read-only / read-write / denied path lists | Outbound controls, proxy; per-host filtering is backend-dependent | Via backend + our Job Object | Process isolation ≥ 26200.9278 on 25H2 (dev machine qualifies) | **Primary candidate.** Same technology Copilot CLI uses for `--sandbox`. Release builds emit required diagnostic telemetry with no opt-out: needs disclosure. |
| AppContainer / LPAC (direct Win32) | Capability- and ACL-based; needs ACL grants on project paths | Capability-gated (internetClient etc.), not per-host | With Job Objects | All Windows 10/11 editions | Fallback if MXC proves unsuitable; more code to own. |
| Job Objects | None | None | Kill-on-close, limits on CPU/memory/process count | All editions | **Always used** together with any provider; not a sandbox by itself. |
| Restricted tokens | Partial (deny SIDs) | None | With Job Objects | All editions | Weak alone; not selected. |
| Windows Sandbox (`wsb`) | Mapped folders only | Configurable on/off | Disposable VM | Pro/Enterprise/Education + virtualization | Strong but heavy (seconds to start). Candidate for high-risk tasks. MXC also has an experimental Windows Sandbox backend. |
| Hyper-V VM / microVM | Strong | Strong | Strong | Hyper-V capable editions | Too heavy for per-task use in v1; MXC microVM backend is experimental. |
| WSL2 / containers | Linux-only toolchains | Strong | Strong | WSL2 installed | Not suitable for Windows toolchains; optional later. |

Decision: ADR-014 (proposed). A Phase 5 spike runs the §8 acceptance tests against MXC `processcontainer` before any autonomous execution is enabled; until then agent tools run only with per-operation approval and no autonomous shell.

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
