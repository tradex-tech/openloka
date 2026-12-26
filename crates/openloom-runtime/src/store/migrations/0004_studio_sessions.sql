CREATE TABLE IF NOT EXISTS studio_sessions (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

ALTER TABLE studio_assets
    ADD COLUMN session_id TEXT REFERENCES studio_sessions(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_studio_assets_session ON studio_assets(session_id, created_at ASC);
