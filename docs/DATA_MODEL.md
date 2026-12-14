# Initial Data Model

## 1. Principles
- SQLite with schema migrations.
- Stable IDs (UUID/ULID or another documented choice).
- UTC timestamps.
- Explicit project ownership on project-scoped records.
- Foreign keys enabled.
- No plaintext secrets.
- Durable execution state and audit records.
- Versioned serialized payloads where structured JSON is appropriate.

This is a conceptual starting point. Inspect existing schema before creating migrations.

## 2. Core entities

### Project
`id`, `name`, `description`, `repository_path`, `default_branch`, `created_at`, `updated_at`, `status`

### Conversation
`id`, `project_id nullable`, `title`, `session_type`, `created_at`, `updated_at`, `archived_at nullable`

### Message
`id`, `conversation_id`, `sequence`, `role`, `content`, `content_format`, `created_at`, `metadata_json`

### AgentDefinition
`id`, `version`, `name`, `description`, `instructions`, `model_preference`, `capabilities_json`, `tool_policy_json`, `enabled`, `created_at`, `updated_at`

### Task
`id`, `project_id`, `title`, `description`, `status`, `priority`, `acceptance_criteria_json`, `created_at`, `updated_at`, `completed_at nullable`

### TaskDependency
`task_id`, `depends_on_task_id`, `dependency_type`

### Execution
`id`, `project_id`, `conversation_id nullable`, `task_id nullable`, `parent_execution_id nullable`, `agent_definition_id`, `provider`, `provider_session_id nullable`, `status`, `scope_json`, `started_at nullable`, `finished_at nullable`, `error_code nullable`, `error_message_redacted nullable`

### ToolInvocation
`id`, `execution_id`, `tool_name`, `arguments_redacted_json`, `status`, `authorization_decision`, `started_at`, `finished_at nullable`, `result_summary nullable`

### Approval
`id`, `project_id`, `execution_id`, `tool_invocation_id nullable`, `request_json_redacted`, `risk_level`, `status`, `created_at`, `decided_at nullable`, `decision_scope_json`

### Policy
`id`, `project_id nullable`, `name`, `version`, `policy_json`, `enabled`, `created_at`, `updated_at`

### Integration
`id`, `project_id nullable`, `kind`, `name`, `configuration_reference`, `permissions_json`, `enabled`, `health_state`, `created_at`, `updated_at`

### Skill
`id`, `project_id nullable`, `name`, `version`, `description`, `content_reference`, `permissions_json`, `enabled`, `created_at`, `updated_at`

### Artifact
`id`, `project_id`, `execution_id nullable`, `kind`, `name`, `storage_reference`, `metadata_json`, `created_at`

### AuditEvent
`id`, `project_id nullable`, `execution_id nullable`, `event_type`, `actor_type`, `actor_id nullable`, `payload_redacted_json`, `created_at`

### RuntimeEvent
`id`, `project_id nullable`, `execution_id nullable`, `event_type`, `schema_version`, `payload_json`, `created_at`

## 3. Isolation requirements
- Every project-owned record references its project.
- Child executions inherit project identity from the parent and cannot override it.
- Queries must scope by project where applicable.
- Cross-project access requires an explicit global-level operation and must never expose private project context to an agent.
- Credentials are references to OS secure storage, not secret values.

## 4. Data lifecycle
Define retention and cleanup for:
- Temporary sandbox files.
- Raw provider event payloads.
- Logs.
- Artifacts.
- Cancelled executions.
- Archived conversations.

Do not delete audit evidence as part of ordinary task cleanup.

## 5. Migrations
- Use ordered migration files.
- Test fresh database creation.
- Test upgrade from previous schema.
- Back up before destructive migrations.
- Handle interrupted migration safely.
