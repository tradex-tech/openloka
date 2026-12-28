CREATE TABLE IF NOT EXISTS arena_runs (
    id TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL,
    prompt TEXT NOT NULL,
    system_prompt TEXT,
    max_tokens INTEGER NOT NULL,
    temperature REAL NOT NULL,
    thinking_budget TEXT NOT NULL,
    winner_model_id TEXT,
    hardware_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS arena_entries (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES arena_runs(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL,
    model_id TEXT NOT NULL,
    model_name TEXT NOT NULL,
    quant TEXT NOT NULL,
    file_size_bytes INTEGER NOT NULL,
    backend TEXT NOT NULL,
    engine_version TEXT NOT NULL,
    status TEXT NOT NULL,
    load_time_ms INTEGER,
    ttft_ms INTEGER,
    prompt_tokens INTEGER,
    completion_tokens INTEGER,
    prompt_tokens_per_sec REAL,
    decode_tokens_per_sec REAL,
    duration_ms INTEGER,
    peak_vram_mb INTEGER,
    peak_ram_mb INTEGER,
    thinking_text TEXT,
    output_text TEXT NOT NULL,
    error_message TEXT
);

CREATE INDEX IF NOT EXISTS idx_arena_entries_run_order
    ON arena_entries (run_id, sort_order);
