# Agent Orchestration Specification

## 1. Authority model
The Rust orchestrator is authoritative. AI agents are untrusted workers that produce plans, results, and tool requests. They cannot authorize operations, alter policy, or independently expand their scope.

## 2. Roles
Initial built-in roles:
- Supervisor
- Software Architect
- Backend Engineer
- Frontend Engineer
- Database Engineer
- QA Engineer
- Security Reviewer
- Code Reviewer
- DevOps Engineer
- Research Agent
- Documentation Agent

Roles are configurable definitions, not hardcoded security boundaries.

## 3. Supervisor workflow
1. Interpret the user request.
2. Identify project and session scope.
3. Propose a structured plan.
4. Identify tasks, dependencies, acceptance criteria, and risks.
5. Recommend agent assignments.
6. Submit the plan to runtime validation.
7. Monitor assigned work.
8. Request review or additional work.
9. Summarize verified outcomes and unresolved issues.

Runtime validates task creation, assignments, concurrency, scopes, and permissions.

## 4. Agent definition
An agent definition includes:
- Stable ID and version.
- Name and description.
- Instructions.
- Preferred model.
- Allowed capabilities.
- Tool allowlist.
- Delegation policy.
- Resource/time limits.
- Expected output schema.
- Scope restrictions.

Do not treat the prompt as enforcement.

## 5. Execution lifecycle
Suggested states:
- Created
- Queued
- Starting
- Running
- WaitingForApproval
- Paused
- Validating
- Succeeded
- Failed
- Cancelled
- TimedOut

Transitions must be validated by the runtime. Persist transitions.

## 6. Delegation
A delegation request must include:
- Parent execution ID.
- Project ID.
- Task ID.
- Proposed child agent definition.
- Objective.
- Scope.
- Expected artifacts.
- Dependencies.
- Requested capabilities.

Runtime validates the request and creates a child execution only when allowed.

## 7. Scheduling
Global scheduling may allocate capacity across projects. It must not share execution context or permissions.

Configurable controls:
- Maximum concurrent top-level executions.
- Maximum total child executions.
- Maximum delegation depth.
- Maximum children per parent.
- Per-project concurrency cap.
- Per-agent concurrency cap.
- Execution timeout.
- Retry count.
- CPU/memory/process limits where enforceable.

Use backpressure. Do not launch unlimited sessions.

## 8. Failure handling
- Distinguish provider errors, tool errors, policy denials, sandbox failures, validation failures, and agent failures.
- Retry only when safe and configured.
- Do not automatically retry non-idempotent operations.
- Preserve partial outputs and logs.
- Allow cancellation to terminate child processes and descendants.
- Prevent orphan processes.

## 9. Integration strategy
Initially use documented Copilot CLI/SDK capabilities. If subagent behavior is provider-managed, represent it accurately in the UI and do not pretend the runtime controls internals it cannot observe. Prefer runtime-managed independent sessions when stronger isolation and observability are required.

### 9.1 Implemented (Phase 4)
Built-in agents: the chat agent (acts as supervisor) and ten roles; architect, security reviewer, code reviewer and research agent are read-only. Limits: 12 tasks per plan, 24 unfinished tasks per conversation, 1-8 agents at once, depth one, two hours per task. Task states used so far: backlog, ready, in progress, done, failed, cancelled. An agent that cannot finish calls `project_report_blocked`, which fails the task with its reason. Not implemented: automatic retries, per-agent and per-project limits, worktrees.

## 10. Acceptance scenarios
- Supervisor proposes a plan and waits for runtime validation.
- Two agents execute independent tasks concurrently.
- A dependent task waits until prerequisites pass.
- A child agent cannot exceed its parent's scope.
- Concurrency limits are enforced.
- Cancellation stops the execution tree.
- Crashes produce recoverable, auditable state.
