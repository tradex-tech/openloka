CREATE TABLE IF NOT EXISTS kv_slot_entries (
    conversation_id TEXT NOT NULL,
    model_id        TEXT NOT NULL,
    slot_filename   TEXT NOT NULL,
    prefix_hash     TEXT NOT NULL,
    size_bytes      INTEGER NOT NULL DEFAULT 0,
    last_used_at    INTEGER NOT NULL,
    PRIMARY KEY (conversation_id, model_id)
);
CREATE INDEX IF NOT EXISTS idx_kv_slot_lru ON kv_slot_entries (last_used_at ASC);

CREATE TABLE IF NOT EXISTS perf_profiles (
    profile_key        TEXT PRIMARY KEY,
    hardware_fp        TEXT NOT NULL,
    backend_kind       TEXT NOT NULL,
    model_arch         TEXT NOT NULL,
    quant_label        TEXT NOT NULL,
    avg_ttft_ms        REAL NOT NULL DEFAULT 0,
    avg_prefill_tps    REAL NOT NULL DEFAULT 0,
    avg_decode_tps     REAL NOT NULL DEFAULT 0,
    swap_fault_events  INTEGER NOT NULL DEFAULT 0,
    sample_count       INTEGER NOT NULL DEFAULT 0,
    updated_at         INTEGER NOT NULL
);
