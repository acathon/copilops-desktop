# CopilOps Desktop — AI Engineering Workspace

CopilOps Desktop is a Windows-first, local-first AI desktop workspace. It provides a conversational interface for working with AI agents, projects, tasks, code, and tools while a Rust runtime enforces execution policy and isolation.

> Product name: **CopilOps Desktop** (renamed from the working name "Nexus" on 2026-12-14; see ADR-010). Short form "CopilOps" is used for internal identifiers such as the extension API.

## Product principles
- Conversation-first, not IDE-first.
- Standalone desktop experience, not a VS Code Workbench clone.
- Copilot CLI/SDK is an execution integration, not the application's authority.
- Rust owns orchestration, permissions, execution, sandboxing, persistence, and audit.
- Agents propose; the runtime authorizes.
- Multiple projects can be open together without sharing project data.
- Agent activity is visible in conversations and in a dedicated dashboard.

## Locked technology direction
- Windows-first shell: WinUI 3 + WebView2.
- Frontend: TypeScript / HTML / CSS.
- Runtime: Rust sidecar.
- Persistence: SQLite.
- Initial agent runtime: official GitHub Copilot CLI/SDK interfaces.
- Editor: optional, on-demand; evaluate Monaco or another embeddable editor.

## Documentation map
- `CLAUDE.md` — instructions for Claude Code.
- `docs/PRODUCT_SPEC.md` — product requirements and user journeys.
- `docs/ARCHITECTURE.md` — system boundaries and component architecture.
- `docs/UI_UX_SPEC.md` — visual and interaction specification.
- `docs/AGENT_ORCHESTRATION.md` — agents, delegation, scheduling, lifecycle.
- `docs/HARNESS_SECURITY.md` — authorization, policy, approvals, threat model.
- `docs/SANDBOX_DESIGN.md` — execution isolation requirements.
- `docs/COPILOT_INTEGRATION.md` — Copilot adapter requirements and verification checklist.
- `docs/EXTENSION_COMPATIBILITY.md` — realistic VS Code extension and integration strategy.
- `docs/DATA_MODEL.md` — initial persistence model.
- `docs/API_PROTOCOL.md` — UI/runtime IPC contract.
- `docs/TESTING_STRATEGY.md` — test layers and acceptance scenarios.
- `docs/ROADMAP.md` — milestones and exit criteria.
- `docs/DECISIONS.md` — architectural decision records.

## Getting started with Claude Code
1. Open the repository root in Claude Code.
2. Ensure `CLAUDE.md` and `docs/` are present.
3. Ask Claude Code to execute the **Phase 0 / Repository Assessment** in `docs/ROADMAP.md`.
4. Review the findings and approve the proposed Phase 1 plan before broad implementation.

Do not assume the technology stack can be built on the current machine until the toolchain and Windows SDK requirements have been checked.

## Status
Planning / repository assessment. No feature should be described as implemented until it exists and passes its acceptance tests.
