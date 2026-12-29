ALTER TABLE projects
    ADD COLUMN strict_grounding INTEGER NOT NULL DEFAULT 0;

ALTER TABLE messages
    ADD COLUMN citations_json TEXT;

CREATE TABLE IF NOT EXISTS rag_documents (
    id               TEXT PRIMARY KEY,
    project_id       TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    file_name        TEXT NOT NULL,
    source_path      TEXT,
    doc_kind         TEXT NOT NULL,
    file_size_bytes  INTEGER NOT NULL,
    mtime_ms         INTEGER NOT NULL,
    sha256           TEXT NOT NULL,
    status           TEXT NOT NULL,
    error_message    TEXT,
    parent_count     INTEGER NOT NULL DEFAULT 0,
    child_count      INTEGER NOT NULL DEFAULT 0,
    estimated_tokens INTEGER NOT NULL DEFAULT 0,
    ocr_pages        INTEGER NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_rag_documents_project
    ON rag_documents (project_id, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_rag_documents_source
    ON rag_documents (project_id, source_path);

CREATE TABLE IF NOT EXISTS rag_parent_blocks (
    id               TEXT PRIMARY KEY,
    document_id      TEXT NOT NULL REFERENCES rag_documents(id) ON DELETE CASCADE,
    project_id       TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    block_index      INTEGER NOT NULL,
    section_path     TEXT NOT NULL,
    locator_label    TEXT NOT NULL,
    is_table         INTEGER NOT NULL DEFAULT 0,
    content          TEXT NOT NULL,
    estimated_tokens INTEGER NOT NULL,
    page_number      INTEGER,
    sheet_name       TEXT,
    line_start       INTEGER,
    line_end         INTEGER
);

CREATE INDEX IF NOT EXISTS idx_rag_parents_project
    ON rag_parent_blocks (project_id, document_id, block_index);

CREATE TABLE IF NOT EXISTS rag_child_chunks (
    id               TEXT PRIMARY KEY,
    parent_block_id  TEXT NOT NULL REFERENCES rag_parent_blocks(id) ON DELETE CASCADE,
    document_id      TEXT NOT NULL REFERENCES rag_documents(id) ON DELETE CASCADE,
    project_id       TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    child_index      INTEGER NOT NULL,
    display_excerpt  TEXT NOT NULL,
    fts_tokens       TEXT NOT NULL,
    embedding_f16    BLOB NOT NULL,
    estimated_tokens INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_rag_children_project
    ON rag_child_chunks (project_id);

CREATE INDEX IF NOT EXISTS idx_rag_children_doc
    ON rag_child_chunks (document_id);

CREATE VIRTUAL TABLE IF NOT EXISTS rag_child_chunks_fts USING fts5(
    child_id UNINDEXED,
    project_id UNINDEXED,
    fts_tokens
);
