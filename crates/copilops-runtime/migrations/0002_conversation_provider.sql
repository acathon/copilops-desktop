-- Phase 2: link conversations to the agent provider session that backs them.
ALTER TABLE conversation ADD COLUMN provider TEXT;
ALTER TABLE conversation ADD COLUMN provider_session_id TEXT;
ALTER TABLE conversation ADD COLUMN model TEXT;
