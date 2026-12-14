# Product Specification

## 1. Product summary
CopilOps Desktop is a standalone AI desktop workspace for conversational work and multi-agent software engineering. Its primary interaction is a natural-language conversation. Advanced execution details are available contextually or through dedicated management screens.

CopilOps Desktop is not a VS Code fork, not a VS Code Workbench clone, and not simply a chat wrapper around a CLI.

Platform and technology: Windows-first desktop application built with Electron (TypeScript + React UI) and a Rust runtime that owns orchestration, security, sandboxing, execution and SQLite persistence (ADR-011). Interaction quality targets Claude Desktop and Mistral Vibe Desktop while keeping CopilOps Desktop's own identity (see `UI_UX_SPEC.md` §1.1).

## 2. Target outcomes
Users can:
- Chat with AI agents.
- Open and switch between multiple projects in one window.
- Ask a Supervisor to plan and delegate work.
- Run specialized agents and subagents.
- Track tasks on a project Kanban board.
- Inspect execution activity, tool calls, diffs, logs, and test results.
- Approve or reject sensitive operations.
- Use connected MCP servers, skills, custom agents, and supported extensions.
- Use models available through their authenticated Copilot environment.

## 3. Primary user journeys

### 3.1 General work session
1. User creates a conversation.
2. User sends a request.
3. Runtime creates a session and routes it to the configured agent runtime.
4. UI streams the response and relevant activity.
5. User can inspect tool activity and artifacts.
6. Conversation is persisted.

### 3.2 Code task
1. User opens or creates a project.
2. User starts a Code session.
3. User describes a feature or bug.
4. Supervisor proposes a plan and task breakdown.
5. Runtime validates the plan and creates tasks.
6. Runtime assigns tasks to eligible agents.
7. Each execution receives a scoped environment.
8. Tool requests are authorized by policy.
9. Sensitive actions pause for approval.
10. Quality gates run.
11. User reviews diffs and results.
12. User accepts or rejects the outcome.

### 3.3 Multi-project workflow
A user may open several project tabs. Each project has independent repository, context, tasks, conversations, credentials, permissions, worktrees, executions, and approvals. The global scheduler may allocate available agent capacity across projects, but it must never merge their data or security contexts.

### 3.4 Agent inspection
The user can inspect an agent from contextual activity or from the Agent Dashboard. Details include task, parent, model, status, allowed tools, execution scope, events, logs, artifacts, errors, and approvals.

## 4. Session types
- **Work:** research, writing, analysis, planning, documentation, general file tasks.
- **Code:** repository-aware engineering, implementation, debugging, testing, review, Git operations.

Both session types share conversation history, runtime events, permissions, and persistence infrastructure.

## 5. Navigation
- New conversation
- Conversations
- Projects
- Tasks
- Agents
- Integrations
- Skills
- Settings

The sidebar also shows recent conversations and open project tabs.

## 6. Project entity
A project contains:
- Identity and display metadata.
- Repository location and Git metadata.
- Project instructions and context sources.
- Conversations.
- Tasks and dependencies.
- Agent executions.
- Worktrees and sandbox references.
- Project-specific policies and integrations.
- Artifacts and audit events.

## 7. Task lifecycle
Initial statuses:
- Backlog
- Ready
- In Progress
- Review
- Testing
- Approval
- Done
- Failed
- Cancelled

The runtime enforces valid transitions. An agent cannot declare a task Done merely by returning a successful message. Completion depends on configured acceptance criteria and validation results.

## 8. Non-functional requirements
- Local-first.
- Recoverable after application or agent process crashes.
- Secure local IPC.
- Least-privilege execution.
- Auditable sensitive operations.
- Responsive streaming UI.
- Low idle resource use (Electron baseline to be measured in Phase 1 and budgeted; the runtime and agent processes must not poll when idle).
- Versioned persistence and IPC schemas.
- Accessible keyboard navigation.
- Clear error and recovery states.

## 9. Out of scope for initial release
- Cloud-hosted multi-tenant service.
- Arbitrary full compatibility with every VS Code extension.
- Autonomous permission escalation.
- Unrestricted access to host filesystem or network.
- Automatic remote Git push or merge without configured authorization.
- Replacing the Copilot product or its authentication system.

## 10. Product acceptance criteria
The first meaningful release must support:
- Create/open projects and multiple project tabs.
- Persistent conversations with streaming responses.
- A real Copilot adapter using verified supported interfaces.
- A Supervisor-driven plan and task workflow.
- Multiple agent executions with observable state.
- Contextual agent activity and Agent Dashboard.
- Runtime-enforced approvals.
- Project isolation tests.
- At least one real sandbox implementation or a clearly disabled execution mode when safe isolation is unavailable.
- Build/test validation and reviewable diffs.
