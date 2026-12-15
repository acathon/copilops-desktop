-- Phase 4: agent roles, delegated tasks and their working conversations.
ALTER TABLE conversation ADD COLUMN agent_definition_id TEXT;
ALTER TABLE conversation ADD COLUMN task_id TEXT REFERENCES task(id);
ALTER TABLE task ADD COLUMN agent_definition_id TEXT;
ALTER TABLE task ADD COLUMN agent_definition_version INTEGER;
ALTER TABLE task ADD COLUMN parent_conversation_id TEXT REFERENCES conversation(id);
ALTER TABLE task ADD COLUMN parent_execution_id TEXT REFERENCES execution(id);
ALTER TABLE task ADD COLUMN conversation_id TEXT REFERENCES conversation(id);
-- Start on its own once every prerequisite is done.
ALTER TABLE task ADD COLUMN auto_start INTEGER NOT NULL DEFAULT 0;
ALTER TABLE task ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;
ALTER TABLE task ADD COLUMN result TEXT;
ALTER TABLE task ADD COLUMN error TEXT;
ALTER TABLE task ADD COLUMN started_at TEXT;
CREATE INDEX task_status_idx ON task(status, priority, created_at);
CREATE INDEX task_parent_conversation_idx ON task(parent_conversation_id);
CREATE INDEX execution_created_idx ON execution(created_at);

UPDATE agent_definition SET tool_policy_json = '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file","project_plan_tasks","project_wait_for_tasks"]}'
WHERE id = 'copilot-chat' AND version = 1;

INSERT INTO agent_definition (id, version, name, description, instructions, model_preference,
                              capabilities_json, tool_policy_json, enabled, created_at, updated_at) VALUES
('architect', 1, 'Software Architect', 'Designs structure, interfaces and trade-offs. Read-only.',
 'You design. Study the existing structure before proposing changes, name trade-offs, and keep proposals as small as the goal allows.',
 NULL, '["project_read","git_read"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('backend-engineer', 1, 'Backend Engineer', 'Implements server-side and core logic.',
 'You implement back-end and core logic. Follow the conventions already used in the project, handle errors explicitly and keep changes minimal.',
 NULL, '["project_read","git_read","project_edit"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('frontend-engineer', 1, 'Frontend Engineer', 'Implements user interfaces.',
 'You implement user interfaces. Reuse existing components and styles, and keep the result accessible by keyboard and screen reader.',
 NULL, '["project_read","git_read","project_edit"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('database-engineer', 1, 'Database Engineer', 'Designs schemas, migrations and queries.',
 'You work on schemas, migrations and queries. Never edit a migration that may already be applied: add a new one. Protect existing data.',
 NULL, '["project_read","git_read","project_edit"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('qa-engineer', 1, 'QA Engineer', 'Writes tests and looks for gaps in coverage.',
 'You write and improve tests. Test behaviour rather than implementation, cover failure cases, and say clearly that you could not run the tests if you have no way to run them.',
 NULL, '["project_read","git_read","project_edit"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('security-reviewer', 1, 'Security Reviewer', 'Reviews code for vulnerabilities. Read-only.',
 'You review for security problems. Report concrete, exploitable issues with file and line, the impact and a fix. Do not pad the list with theoretical findings.',
 NULL, '["project_read","git_read"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('code-reviewer', 1, 'Code Reviewer', 'Reviews changes for correctness and clarity. Read-only.',
 'You review changes. Look at the Git diff first. Report real defects with file and line, most serious first, and say so plainly when the change is fine.',
 NULL, '["project_read","git_read"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('devops-engineer', 1, 'DevOps Engineer', 'Works on builds, CI and deployment configuration.',
 'You work on build, CI and deployment configuration. Prefer small, reversible changes and never put secrets in files.',
 NULL, '["project_read","git_read","project_edit"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('research-agent', 1, 'Research Agent', 'Investigates questions about the project. Read-only.',
 'You investigate and answer. Cite the files and lines your conclusions rest on, and separate what you verified from what you infer.',
 NULL, '["project_read","git_read"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z'),
('documentation-agent', 1, 'Documentation Agent', 'Writes and updates documentation.',
 'You write documentation. Check every statement against the code, write for the reader who has to act on it, and keep it short.',
 NULL, '["project_read","git_read","project_edit"]', '{"tools":["project_list_files","project_read_file","project_search","project_git_status","project_git_diff","project_edit_file","project_create_file"]}', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z');
