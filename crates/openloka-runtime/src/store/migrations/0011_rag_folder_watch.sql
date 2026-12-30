CREATE TABLE IF NOT EXISTS rag_watched_folders (
    id                TEXT PRIMARY KEY,
    project_id        TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    folder_path       TEXT NOT NULL,
    enabled           INTEGER NOT NULL DEFAULT 1,
    recursive         INTEGER NOT NULL DEFAULT 1,
    status            TEXT NOT NULL DEFAULT 'idle',
    tracked_files     INTEGER NOT NULL DEFAULT 0,
    last_sync_at      INTEGER,
    last_error        TEXT,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL,
    UNIQUE(project_id, folder_path)
);

CREATE INDEX IF NOT EXISTS idx_rag_watched_folders_project
    ON rag_watched_folders (project_id);

ALTER TABLE rag_documents
    ADD COLUMN watched_folder_id TEXT REFERENCES rag_watched_folders(id) ON DELETE SET NULL;

ALTER TABLE rag_child_chunks
    ADD COLUMN chunk_sha256 TEXT;

CREATE INDEX IF NOT EXISTS idx_rag_children_doc_sha
    ON rag_child_chunks (document_id, chunk_sha256);
