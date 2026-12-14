-- Phase 3: pinned projects, and listing Work / Code conversations by mode.
ALTER TABLE project ADD COLUMN pinned_at TEXT;
CREATE INDEX conversation_session_updated_idx ON conversation(session_type, updated_at);
