-- Phase 3: the built-in conversation agent, so Code turns can be recorded as executions.
INSERT INTO agent_definition (id, version, name, description, instructions, model_preference,
                              capabilities_json, tool_policy_json, enabled, created_at, updated_at)
VALUES ('copilot-chat', 1, 'GitHub Copilot', 'Conversation agent backed by GitHub Copilot',
        'Built-in CopilOps conversation agent.', NULL,
        '["chat","project_read","git_read","project_edit"]',
        '{"project_read":"allow","git_read":"allow","project_edit":"approval","execute":"deny"}',
        1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z');
ALTER TABLE approval ADD COLUMN conversation_id TEXT REFERENCES conversation(id);
CREATE INDEX tool_invocation_execution_idx ON tool_invocation(execution_id);
