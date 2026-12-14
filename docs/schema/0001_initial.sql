-- CopilOps Desktop — initial schema DRAFT (Phase 0 deliverable, not yet applied).
-- Owned by copilops-runtime. IDs are UUIDv7 TEXT; timestamps are RFC 3339 UTC TEXT.
-- Applied with PRAGMA foreign_keys = ON. No secret values are stored anywhere in this schema.

CREATE TABLE schema_migration (
  version     INTEGER PRIMARY KEY,
  name        TEXT NOT NULL,
  checksum    TEXT NOT NULL,
  applied_at  TEXT NOT NULL
);

CREATE TABLE project (
  id               TEXT PRIMARY KEY,
  name             TEXT NOT NULL,
  description      TEXT,
  repository_path  TEXT NOT NULL,
  default_branch   TEXT,
  status           TEXT NOT NULL CHECK (status IN ('active','archived')),
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL
);
CREATE UNIQUE INDEX project_repository_path_uq ON project(repository_path COLLATE NOCASE);

CREATE TABLE conversation (
  id            TEXT PRIMARY KEY,
  project_id    TEXT REFERENCES project(id) ON DELETE RESTRICT,
  title         TEXT NOT NULL,
  session_type  TEXT NOT NULL CHECK (session_type IN ('work','code')),
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL,
  archived_at   TEXT
);
CREATE INDEX conversation_project_idx ON conversation(project_id, updated_at);

CREATE TABLE message (
  id               TEXT PRIMARY KEY,
  conversation_id  TEXT NOT NULL REFERENCES conversation(id) ON DELETE CASCADE,
  sequence         INTEGER NOT NULL,
  role             TEXT NOT NULL CHECK (role IN ('user','assistant','system','tool')),
  content          TEXT NOT NULL,
  content_format   TEXT NOT NULL DEFAULT 'markdown',
  metadata_json    TEXT NOT NULL DEFAULT '{}',
  created_at       TEXT NOT NULL,
  UNIQUE (conversation_id, sequence)
);

CREATE TABLE agent_definition (
  id                 TEXT NOT NULL,
  version            INTEGER NOT NULL,
  name               TEXT NOT NULL,
  description        TEXT,
  instructions       TEXT NOT NULL,
  model_preference   TEXT,
  capabilities_json  TEXT NOT NULL DEFAULT '[]',
  tool_policy_json   TEXT NOT NULL DEFAULT '{}',
  enabled            INTEGER NOT NULL DEFAULT 1,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL,
  PRIMARY KEY (id, version)
);

CREATE TABLE task (
  id                        TEXT PRIMARY KEY,
  project_id                TEXT NOT NULL REFERENCES project(id) ON DELETE RESTRICT,
  title                     TEXT NOT NULL,
  description               TEXT,
  status                    TEXT NOT NULL CHECK (status IN ('backlog','ready','in_progress','review','testing','approval','done','failed','cancelled')),
  priority                  INTEGER NOT NULL DEFAULT 0,
  acceptance_criteria_json  TEXT NOT NULL DEFAULT '[]',
  created_at                TEXT NOT NULL,
  updated_at                TEXT NOT NULL,
  completed_at              TEXT
);
CREATE INDEX task_project_status_idx ON task(project_id, status);

CREATE TABLE task_dependency (
  task_id             TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
  depends_on_task_id  TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
  dependency_type     TEXT NOT NULL DEFAULT 'finish_to_start',
  PRIMARY KEY (task_id, depends_on_task_id),
  CHECK (task_id <> depends_on_task_id)
);
-- Same-project constraint for dependencies is enforced by the runtime (SQLite CHECK cannot reference other rows).

CREATE TABLE execution (
  id                      TEXT PRIMARY KEY,
  project_id              TEXT NOT NULL REFERENCES project(id) ON DELETE RESTRICT,
  conversation_id         TEXT REFERENCES conversation(id),
  task_id                 TEXT REFERENCES task(id),
  parent_execution_id     TEXT REFERENCES execution(id),
  agent_definition_id     TEXT NOT NULL,
  agent_definition_version INTEGER NOT NULL,
  provider                TEXT NOT NULL,
  provider_session_id     TEXT,
  status                  TEXT NOT NULL CHECK (status IN ('created','queued','starting','running','waiting_for_approval','paused','validating','succeeded','failed','cancelled','timed_out')),
  scope_json              TEXT NOT NULL,
  started_at              TEXT,
  finished_at             TEXT,
  error_code              TEXT,
  error_message_redacted  TEXT,
  created_at              TEXT NOT NULL,
  FOREIGN KEY (agent_definition_id, agent_definition_version) REFERENCES agent_definition(id, version)
);
CREATE INDEX execution_project_status_idx ON execution(project_id, status);
CREATE INDEX execution_parent_idx ON execution(parent_execution_id);
-- Child executions must carry their parent's project_id: enforced by trigger below.
CREATE TRIGGER execution_child_same_project
BEFORE INSERT ON execution
WHEN NEW.parent_execution_id IS NOT NULL
 AND NEW.project_id <> (SELECT project_id FROM execution WHERE id = NEW.parent_execution_id)
BEGIN
  SELECT RAISE(ABORT, 'child execution must inherit parent project_id');
END;

CREATE TABLE tool_invocation (
  id                       TEXT PRIMARY KEY,
  execution_id             TEXT NOT NULL REFERENCES execution(id) ON DELETE CASCADE,
  tool_name                TEXT NOT NULL,
  arguments_redacted_json  TEXT NOT NULL,
  operation_hash           TEXT NOT NULL,
  status                   TEXT NOT NULL CHECK (status IN ('proposed','denied','awaiting_approval','running','succeeded','failed','cancelled')),
  authorization_decision   TEXT NOT NULL CHECK (authorization_decision IN ('allow','deny','approval_required','pending')),
  started_at               TEXT,
  finished_at              TEXT,
  result_summary           TEXT,
  created_at               TEXT NOT NULL
);

CREATE TABLE approval (
  id                     TEXT PRIMARY KEY,
  project_id             TEXT NOT NULL REFERENCES project(id) ON DELETE RESTRICT,
  execution_id           TEXT NOT NULL REFERENCES execution(id),
  tool_invocation_id     TEXT REFERENCES tool_invocation(id),
  operation_hash         TEXT NOT NULL,
  request_json_redacted  TEXT NOT NULL,
  reason                 TEXT,
  risk_level             TEXT NOT NULL CHECK (risk_level IN ('low','medium','high','critical')),
  status                 TEXT NOT NULL CHECK (status IN ('pending','approved','rejected','expired','cancelled')),
  decision_scope_json    TEXT,
  decided_by             TEXT,
  decision_channel       TEXT CHECK (decision_channel IN ('renderer','native_dialog')),
  created_at             TEXT NOT NULL,
  expires_at             TEXT NOT NULL,
  decided_at             TEXT
);
CREATE INDEX approval_project_status_idx ON approval(project_id, status);

CREATE TABLE policy (
  id           TEXT PRIMARY KEY,
  project_id   TEXT REFERENCES project(id),
  name         TEXT NOT NULL,
  version      INTEGER NOT NULL,
  policy_json  TEXT NOT NULL,
  enabled      INTEGER NOT NULL DEFAULT 1,
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);

CREATE TABLE integration (
  id                       TEXT PRIMARY KEY,
  project_id               TEXT REFERENCES project(id),
  kind                     TEXT NOT NULL CHECK (kind IN ('mcp','native_extension','copilot_agent')),
  name                     TEXT NOT NULL,
  configuration_reference  TEXT NOT NULL,
  permissions_json         TEXT NOT NULL DEFAULT '{}',
  enabled                  INTEGER NOT NULL DEFAULT 0,
  health_state             TEXT NOT NULL DEFAULT 'unknown',
  created_at               TEXT NOT NULL,
  updated_at               TEXT NOT NULL
);

CREATE TABLE skill (
  id                 TEXT PRIMARY KEY,
  project_id         TEXT REFERENCES project(id),
  name               TEXT NOT NULL,
  version            TEXT NOT NULL,
  description        TEXT,
  content_reference  TEXT NOT NULL,
  permissions_json   TEXT NOT NULL DEFAULT '{}',
  enabled            INTEGER NOT NULL DEFAULT 0,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);

CREATE TABLE artifact (
  id                 TEXT PRIMARY KEY,
  project_id         TEXT NOT NULL REFERENCES project(id) ON DELETE RESTRICT,
  execution_id       TEXT REFERENCES execution(id),
  kind               TEXT NOT NULL,
  name               TEXT NOT NULL,
  storage_reference  TEXT NOT NULL,
  metadata_json      TEXT NOT NULL DEFAULT '{}',
  created_at         TEXT NOT NULL
);

-- Append-only: UPDATE and DELETE are rejected by triggers; retention is handled by explicit archival, never ordinary cleanup.
CREATE TABLE audit_event (
  id                     TEXT PRIMARY KEY,
  project_id             TEXT REFERENCES project(id),
  execution_id           TEXT REFERENCES execution(id),
  event_type             TEXT NOT NULL,
  actor_type             TEXT NOT NULL CHECK (actor_type IN ('user','runtime','agent','system')),
  actor_id               TEXT,
  payload_redacted_json  TEXT NOT NULL,
  created_at             TEXT NOT NULL
);
CREATE TRIGGER audit_event_no_update BEFORE UPDATE ON audit_event BEGIN SELECT RAISE(ABORT, 'audit_event is append-only'); END;
CREATE TRIGGER audit_event_no_delete BEFORE DELETE ON audit_event BEGIN SELECT RAISE(ABORT, 'audit_event is append-only'); END;

CREATE TABLE runtime_event (
  seq              INTEGER PRIMARY KEY AUTOINCREMENT,
  id               TEXT NOT NULL UNIQUE,
  project_id       TEXT REFERENCES project(id),
  conversation_id  TEXT REFERENCES conversation(id),
  execution_id     TEXT REFERENCES execution(id),
  event_type       TEXT NOT NULL,
  schema_version   INTEGER NOT NULL,
  payload_json     TEXT NOT NULL,
  created_at       TEXT NOT NULL
);
CREATE INDEX runtime_event_project_seq_idx ON runtime_event(project_id, seq);

CREATE TABLE setting (
  scope       TEXT NOT NULL,   -- 'global' or a project id
  key         TEXT NOT NULL,
  value_json  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  PRIMARY KEY (scope, key)
);
