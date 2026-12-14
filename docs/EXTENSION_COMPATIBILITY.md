# Extension and Integration Compatibility

## 1. Objective
Provide an extensible ecosystem without making the VS Code Workbench the application's primary UI.

## 2. Compatibility categories
Keep these categories distinct:

### Native CopilOps extensions
Extensions built against a CopilOps-defined API. This API must be versioned, permissioned, and documented.

### MCP integrations
External tools exposed through supported MCP transports. Each server receives explicit permissions and isolated configuration.

### Skills
Reusable instruction packages with optional reference files and scripts. Skills are untrusted content and cannot override runtime policy.

### Copilot custom agents and tools
Provider-native capabilities exposed through the verified Copilot adapter.

### VS Code extensions
Extensions requiring the VS Code Extension API need a compatible Extension Host environment. Installing an extension package alone does not make it compatible.

## 3. Strategy
Investigate these approaches:
1. Native CopilOps extension API for first-party integrations.
2. MCP as the preferred cross-tool integration mechanism.
3. A managed or companion VS Code Extension Host only if it can be supported reliably.
4. A narrow bridge for selected VS Code extensions where the required API surface is practical.

Do not embed the complete VS Code Workbench as the main interface.

## 4. Compatibility levels
Expose honest compatibility labels:
- Native.
- Supported through MCP.
- Supported through compatibility host.
- Partial / limited.
- Unsupported.

Document tested extension versions and API coverage.

## 5. Extension security
- Explicit installation consent.
- Declared capabilities and permissions.
- No implicit access to all projects.
- Isolated extension configuration.
- Runtime authorization for tool actions.
- Logging and disable/uninstall controls.
- Treat extension output as untrusted.

## 6. Phase 0 research questions
- Which extensions are actually required by the product?
- Which rely on UI contributions versus language services or commands?
- Can a managed Extension Host run without the Workbench for the desired subset?
- What licensing and redistribution constraints apply?
- What APIs must CopilOps Desktop implement or bridge?
- What maintenance burden does each approach create?

Deliver a recommendation with a tested proof of concept before promising broad compatibility.
