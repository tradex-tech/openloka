use openloom_core::{
    AnonymousHardwareSpec, AppError, ArenaEntry, ArenaEntryStatus, ArenaRun, BackendKind,
    ThinkingBudget,
};
use rusqlite::{params, OptionalExtension};

use super::Store;

fn parse_backend(s: &str) -> BackendKind {
    match s.trim().to_ascii_lowercase().as_str() {
        "cuda" => BackendKind::Cuda,
        "vulkan" => BackendKind::Vulkan,
        "rocm" => BackendKind::Rocm,
        "metal" => BackendKind::Metal,
        "openvino" => BackendKind::OpenVino,
        _ => BackendKind::Cpu,
    }
}

fn backend_to_str(b: BackendKind) -> &'static str {
    match b {
        BackendKind::Cuda => "cuda",
        BackendKind::Vulkan => "vulkan",
        BackendKind::Rocm => "rocm",
        BackendKind::Metal => "metal",
        BackendKind::OpenVino => "openvino",
        BackendKind::Cpu => "cpu",
    }
}

fn parse_thinking_budget(s: &str) -> ThinkingBudget {
    match s.trim().to_ascii_lowercase().as_str() {
        "off" => ThinkingBudget::Off,
        "concise" => ThinkingBudget::Concise,
        "deep" => ThinkingBudget::Deep,
        _ => ThinkingBudget::Auto,
    }
}

fn thinking_budget_to_str(b: ThinkingBudget) -> &'static str {
    match b {
        ThinkingBudget::Auto => "auto",
        ThinkingBudget::Off => "off",
        ThinkingBudget::Concise => "concise",
        ThinkingBudget::Deep => "deep",
    }
}

impl Store {
    pub fn insert_arena_run(&self, run: &ArenaRun) -> Result<(), AppError> {
        let hw_json = serde_json::to_string(&run.hardware_summary)
            .map_err(|e| AppError::Database(format!("Failed serializing arena hardware: {e}")))?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO arena_runs (id, created_at, prompt, system_prompt, max_tokens, temperature, thinking_budget, winner_model_id, hardware_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    run.id,
                    run.created_at,
                    run.prompt,
                    run.system_prompt,
                    run.max_tokens as i64,
                    run.temperature as f64,
                    thinking_budget_to_str(run.thinking_budget),
                    run.winner_model_id,
                    hw_json,
                ],
            )
            .map_err(|e| AppError::Database(format!("Failed inserting arena run: {e}")))?;
            Ok(())
        })?;
        for (idx, entry) in run.entries.iter().enumerate() {
            self.upsert_arena_entry(entry, idx)?;
        }
        Ok(())
    }

    pub fn upsert_arena_entry(&self, entry: &ArenaEntry, sort_order: usize) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO arena_entries (
                    id, run_id, sort_order, model_id, model_name, quant, file_size_bytes,
                    backend, engine_version, status, load_time_ms, ttft_ms,
                    prompt_tokens, completion_tokens, prompt_tokens_per_sec, decode_tokens_per_sec,
                    duration_ms, peak_vram_mb, peak_ram_mb, thinking_text, output_text, error_message
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20, ?21, ?22
                )
                ON CONFLICT(id) DO UPDATE SET
                    sort_order = excluded.sort_order,
                    backend = excluded.backend,
                    engine_version = excluded.engine_version,
                    status = excluded.status,
                    load_time_ms = excluded.load_time_ms,
                    ttft_ms = excluded.ttft_ms,
                    prompt_tokens = excluded.prompt_tokens,
                    completion_tokens = excluded.completion_tokens,
                    prompt_tokens_per_sec = excluded.prompt_tokens_per_sec,
                    decode_tokens_per_sec = excluded.decode_tokens_per_sec,
                    duration_ms = excluded.duration_ms,
                    peak_vram_mb = excluded.peak_vram_mb,
                    peak_ram_mb = excluded.peak_ram_mb,
                    thinking_text = excluded.thinking_text,
                    output_text = excluded.output_text,
                    error_message = excluded.error_message",
                params![
                    entry.id,
                    entry.run_id,
                    sort_order as i64,
                    entry.model_id,
                    entry.model_name,
                    entry.quant,
                    entry.file_size_bytes as i64,
                    backend_to_str(entry.backend),
                    entry.engine_version,
                    entry.status.as_str(),
                    entry.load_time_ms.map(|v| v as i64),
                    entry.ttft_ms.map(|v| v as i64),
                    entry.prompt_tokens.map(|v| v as i64),
                    entry.completion_tokens.map(|v| v as i64),
                    entry.prompt_tokens_per_sec,
                    entry.decode_tokens_per_sec,
                    entry.duration_ms.map(|v| v as i64),
                    entry.peak_vram_mb.map(|v| v as i64),
                    entry.peak_ram_mb.map(|v| v as i64),
                    entry.thinking_text,
                    entry.output_text,
                    entry.error_message,
                ],
            )
            .map_err(|e| AppError::Database(format!("Failed upserting arena entry: {e}")))?;
            Ok(())
        })
    }

    pub fn list_arena_runs(&self, limit: usize) -> Result<Vec<ArenaRun>, AppError> {
        let mut runs = self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, created_at, prompt, system_prompt, max_tokens, temperature, thinking_budget, winner_model_id, hardware_json
                     FROM arena_runs
                     ORDER BY created_at DESC
                     LIMIT ?1",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![limit.max(1) as i64], map_run_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })?;
        for run in &mut runs {
            run.entries = self.list_arena_entries(&run.id)?;
        }
        Ok(runs)
    }

    pub fn get_arena_run(&self, run_id: &str) -> Result<ArenaRun, AppError> {
        let mut run = self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, created_at, prompt, system_prompt, max_tokens, temperature, thinking_budget, winner_model_id, hardware_json
                 FROM arena_runs
                 WHERE id = ?1",
                params![run_id],
                map_run_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))?
            .ok_or_else(|| AppError::NotFound(format!("Arena run not found: {run_id}")))
        })?;
        run.entries = self.list_arena_entries(&run.id)?;
        Ok(run)
    }

    fn list_arena_entries(&self, run_id: &str) -> Result<Vec<ArenaEntry>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, run_id, model_id, model_name, quant, file_size_bytes, backend, engine_version,
                            status, load_time_ms, ttft_ms, prompt_tokens, completion_tokens,
                            prompt_tokens_per_sec, decode_tokens_per_sec, duration_ms,
                            peak_vram_mb, peak_ram_mb, thinking_text, output_text, error_message
                     FROM arena_entries
                     WHERE run_id = ?1
                     ORDER BY sort_order ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![run_id], |row| {
                    let backend_raw: String = row.get(6)?;
                    let status_raw: String = row.get(8)?;
                    Ok(ArenaEntry {
                        id: row.get(0)?,
                        run_id: row.get(1)?,
                        model_id: row.get(2)?,
                        model_name: row.get(3)?,
                        quant: row.get(4)?,
                        file_size_bytes: row.get::<_, i64>(5)?.max(0) as u64,
                        backend: parse_backend(&backend_raw),
                        engine_version: row.get(7)?,
                        status: ArenaEntryStatus::from_db(&status_raw),
                        load_time_ms: row.get::<_, Option<i64>>(9)?.map(|v| v.max(0) as u64),
                        ttft_ms: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u64),
                        prompt_tokens: row.get::<_, Option<i64>>(11)?.map(|v| v.max(0) as u32),
                        completion_tokens: row.get::<_, Option<i64>>(12)?.map(|v| v.max(0) as u32),
                        prompt_tokens_per_sec: row.get(13)?,
                        decode_tokens_per_sec: row.get(14)?,
                        duration_ms: row.get::<_, Option<i64>>(15)?.map(|v| v.max(0) as u64),
                        peak_vram_mb: row.get::<_, Option<i64>>(16)?.map(|v| v.max(0) as u32),
                        peak_ram_mb: row.get::<_, Option<i64>>(17)?.map(|v| v.max(0) as u32),
                        thinking_text: row.get(18)?,
                        output_text: row.get(19)?,
                        error_message: row.get(20)?,
                    })
                })
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn set_arena_winner(&self, run_id: &str, model_id: Option<&str>) -> Result<(), AppError> {
        self.with_conn(|conn| {
            let affected = conn
                .execute(
                    "UPDATE arena_runs SET winner_model_id = ?1 WHERE id = ?2",
                    params![model_id, run_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            if affected == 0 {
                return Err(AppError::NotFound(format!("Arena run not found: {run_id}")));
            }
            Ok(())
        })
    }

    pub fn delete_arena_run(&self, run_id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM arena_runs WHERE id = ?1", params![run_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }
}

fn map_run_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ArenaRun> {
    let thinking_raw: String = row.get(6)?;
    let hw_json: String = row.get(8)?;
    let hardware_summary: AnonymousHardwareSpec = serde_json::from_str(&hw_json)
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, Box::new(e))
        })?;
    Ok(ArenaRun {
        id: row.get(0)?,
        created_at: row.get(1)?,
        prompt: row.get(2)?,
        system_prompt: row.get(3)?,
        max_tokens: row.get::<_, i64>(4)?.max(1) as u32,
        temperature: row.get::<_, f64>(5)? as f32,
        thinking_budget: parse_thinking_budget(&thinking_raw),
        winner_model_id: row.get(7)?,
        hardware_summary,
        entries: Vec::new(),
    })
}
