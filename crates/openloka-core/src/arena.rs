use std::collections::HashSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::acceleration::{classify_hardware, HardwareClass};
use crate::error::AppError;
use crate::planner::GIB;
use crate::types::{BackendKind, HardwareSnapshot, ThinkingBudget};

pub const ARENA_SCHEMA_VERSION: &str = "1.0";
pub const ARENA_MAX_MODELS: usize = 6;
pub const ARENA_MIN_TOKENS: u32 = 16;
pub const ARENA_MAX_TOKENS: u32 = 4096;
pub const ARENA_PRIVACY_GUARANTEE: &str =
    "Zero PII: contains only anonymous hardware specs, model names, and numeric benchmark metrics. Prompts, outputs, paths, and identifiers are never included.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ArenaPromptPreset {
    pub id: String,
    pub category: String,
    pub prompt: String,
    pub recommended_max_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ArenaRunRequest {
    pub prompt: String,
    pub system_prompt: Option<String>,
    pub model_ids: Vec<String>,
    pub max_tokens: u32,
    pub temperature: f32,
    pub thinking_budget: ThinkingBudget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum ArenaEntryStatus {
    Pending,
    Loading,
    Generating,
    Done,
    Error,
    Cancelled,
}

impl ArenaEntryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ArenaEntryStatus::Pending => "pending",
            ArenaEntryStatus::Loading => "loading",
            ArenaEntryStatus::Generating => "generating",
            ArenaEntryStatus::Done => "done",
            ArenaEntryStatus::Error => "error",
            ArenaEntryStatus::Cancelled => "cancelled",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "loading" => ArenaEntryStatus::Loading,
            "generating" => ArenaEntryStatus::Generating,
            "done" => ArenaEntryStatus::Done,
            "error" => ArenaEntryStatus::Error,
            "cancelled" => ArenaEntryStatus::Cancelled,
            _ => ArenaEntryStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ArenaEntry {
    pub id: String,
    pub run_id: String,
    pub model_id: String,
    pub model_name: String,
    pub quant: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub file_size_bytes: u64,
    pub backend: BackendKind,
    pub engine_version: String,
    pub status: ArenaEntryStatus,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub load_time_ms: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ttft_ms: Option<u64>,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    pub prompt_tokens_per_sec: Option<f64>,
    pub decode_tokens_per_sec: Option<f64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub duration_ms: Option<u64>,
    pub peak_vram_mb: Option<u32>,
    pub peak_ram_mb: Option<u32>,
    pub thinking_text: Option<String>,
    pub output_text: String,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct AnonymousHardwareSpec {
    pub schema_version: String,
    #[serde(alias = "openloomVersion")]
    pub openloka_version: String,
    pub os_family: String,
    pub arch: String,
    pub cpu_model: String,
    pub cpu_physical_cores: u32,
    pub cpu_p_cores: Option<u32>,
    pub ram_total_gb: u32,
    pub gpu_vendor: String,
    pub gpu_name: String,
    pub gpu_is_integrated: bool,
    pub gpu_vram_gb: f64,
    pub hardware_class: HardwareClass,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ArenaRun {
    pub id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    pub prompt: String,
    pub system_prompt: Option<String>,
    pub max_tokens: u32,
    pub temperature: f32,
    pub thinking_budget: ThinkingBudget,
    pub winner_model_id: Option<String>,
    pub hardware_summary: AnonymousHardwareSpec,
    pub entries: Vec<ArenaEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct AnonymousScorecardEntry {
    pub model_name: String,
    pub quant: String,
    pub file_size_gb: f64,
    pub backend: BackendKind,
    pub engine_version: String,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub load_time_ms: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub ttft_ms: Option<u64>,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    pub prompt_tokens_per_sec: Option<f64>,
    pub decode_tokens_per_sec: Option<f64>,
    pub peak_vram_mb: Option<u32>,
    pub peak_ram_mb: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct AnonymousHardwareScorecard {
    pub schema_version: String,
    pub generated_date: String,
    #[serde(alias = "openloomVersion")]
    pub openloka_version: String,
    pub hardware: AnonymousHardwareSpec,
    pub max_tokens: u32,
    pub thinking_budget: ThinkingBudget,
    pub entries: Vec<AnonymousScorecardEntry>,
    pub privacy_guarantee: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ArenaScorecardBundle {
    pub scorecard: AnonymousHardwareScorecard,
    pub markdown: String,
    pub svg: String,
}

pub fn default_arena_presets() -> Vec<ArenaPromptPreset> {
    vec![
        ArenaPromptPreset {
            id: "coding".to_string(),
            category: "coding".to_string(),
            prompt: "Write a clean Rust function that merges overlapping integer intervals, explain its time and space complexity in two bullet points, and include one concise unit test.".to_string(),
            recommended_max_tokens: 512,
        },
        ArenaPromptPreset {
            id: "reasoning".to_string(),
            category: "reasoning".to_string(),
            prompt: "Three boxes are labeled Apples, Oranges, and Mixed, and every label is wrong. You may pick only one fruit from one box without looking inside. Which box do you pick from, and how do you deduce all three labels?".to_string(),
            recommended_max_tokens: 384,
        },
        ArenaPromptPreset {
            id: "creative".to_string(),
            category: "creative".to_string(),
            prompt: "Write a vivid 120-word opening paragraph for a quiet sci-fi story set inside a rain-soaked night market floating above a misty mountain valley.".to_string(),
            recommended_max_tokens: 384,
        },
        ArenaPromptPreset {
            id: "multilingual".to_string(),
            category: "multilingual".to_string(),
            prompt: "Summarize why local-first AI matters for everyday laptop users in three crisp Traditional Chinese bullet points, then translate the same three bullet points into natural English.".to_string(),
            recommended_max_tokens: 512,
        },
    ]
}

/// Validates an Arena request and returns deduplicated model IDs preserving selection order.
pub fn validate_arena_request(req: &ArenaRunRequest) -> Result<Vec<String>, AppError> {
    if req.prompt.trim().is_empty() {
        return Err(AppError::InvalidArgument(
            "Arena prompt cannot be empty".to_string(),
        ));
    }
    if !(ARENA_MIN_TOKENS..=ARENA_MAX_TOKENS).contains(&req.max_tokens) {
        return Err(AppError::InvalidArgument(format!(
            "max_tokens must be between {ARENA_MIN_TOKENS} and {ARENA_MAX_TOKENS}"
        )));
    }
    if !req.temperature.is_finite() || !(0.0..=2.0).contains(&req.temperature) {
        return Err(AppError::InvalidArgument(
            "temperature must be between 0.0 and 2.0".to_string(),
        ));
    }

    let mut seen = HashSet::new();
    let mut dedup = Vec::new();
    for raw in &req.model_ids {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            dedup.push(trimmed.to_string());
        }
    }
    if dedup.is_empty() {
        return Err(AppError::InvalidArgument(
            "Select at least 1 model for comparison".to_string(),
        ));
    }
    if dedup.len() > ARENA_MAX_MODELS {
        return Err(AppError::InvalidArgument(format!(
            "At most {ARENA_MAX_MODELS} models can be compared in a single serial run"
        )));
    }
    Ok(dedup)
}

/// Strips any directory/drive path segments and trailing `.gguf` extension from a model name.
pub fn sanitize_model_display_name(raw: &str) -> String {
    let normalized = raw.trim().replace('\\', "/");
    let base = normalized.rsplit('/').next().unwrap_or(normalized.as_str()).trim();
    let stripped = base
        .strip_suffix(".gguf")
        .or_else(|| base.strip_suffix(".GGUF"))
        .unwrap_or(base)
        .trim();
    if stripped.is_empty() {
        "local-model".to_string()
    } else {
        stripped.chars().take(96).collect()
    }
}

fn gpu_vendor_name(vendor_id: u32, gpu_name: &str) -> String {
    match vendor_id {
        0x10DE => "NVIDIA".to_string(),
        0x8086 => "Intel".to_string(),
        0x1002 => "AMD".to_string(),
        0x106B => "Apple".to_string(),
        0x5143 => "Qualcomm".to_string(),
        _ => {
            let lower = gpu_name.to_ascii_lowercase();
            if lower.contains("nvidia") || lower.contains("geforce") || lower.contains("rtx") {
                "NVIDIA".to_string()
            } else if lower.contains("intel") || lower.contains("arc") {
                "Intel".to_string()
            } else if lower.contains("amd") || lower.contains("radeon") {
                "AMD".to_string()
            } else if lower.contains("apple") {
                "Apple".to_string()
            } else {
                "Unknown".to_string()
            }
        }
    }
}

/// Rounds a byte count to the nearest 0.5 GiB increment for non-fingerprinting reporting.
fn round_half_gb(bytes: u64) -> f64 {
    let gb = bytes as f64 / GIB as f64;
    (gb * 2.0).round() / 2.0
}

fn round_tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Builds a strictly anonymized hardware specification with rounded capacities and zero identifiers.
pub fn build_anonymous_hardware_spec(
    hw: &HardwareSnapshot,
    openloka_version: &str,
    os_family: &str,
    arch: &str,
) -> AnonymousHardwareSpec {
    let primary_gpu = hw
        .selected_gpu_index
        .and_then(|idx| hw.gpus.get(idx))
        .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter))
        .or_else(|| hw.gpus.first());

    let (gpu_vendor, gpu_name, gpu_is_integrated, gpu_vram_gb) = match primary_gpu {
        Some(g) => {
            let effective_bytes = if g.is_integrated {
                g.dedicated_vram_bytes.max(g.shared_system_memory_bytes)
            } else {
                g.dedicated_vram_bytes
            };
            (
                gpu_vendor_name(g.vendor_id, &g.name),
                g.name.trim().to_string(),
                g.is_integrated,
                round_half_gb(effective_bytes),
            )
        }
        None => ("CPU".to_string(), "CPU Only".to_string(), false, 0.0),
    };

    let ram_total_gb = (hw.total_ram_bytes as f64 / GIB as f64).round().max(1.0) as u32;
    let hw_class = classify_hardware(hw, hw.recommended_backend);

    AnonymousHardwareSpec {
        schema_version: ARENA_SCHEMA_VERSION.to_string(),
        openloka_version: openloka_version.trim().to_string(),
        os_family: os_family.trim().to_string(),
        arch: arch.trim().to_string(),
        cpu_model: hw.cpu_brand.trim().to_string(),
        cpu_physical_cores: hw.physical_cores as u32,
        cpu_p_cores: (hw.p_core_count > 0 && hw.p_core_count < hw.physical_cores)
            .then_some(hw.p_core_count as u32),
        ram_total_gb,
        gpu_vendor,
        gpu_name,
        gpu_is_integrated,
        gpu_vram_gb,
        hardware_class: hw_class,
    }
}

/// Builds a strictly zero-PII scorecard containing only completed entries' numeric telemetry.
pub fn build_anonymous_scorecard(run: &ArenaRun, generated_date: &str) -> AnonymousHardwareScorecard {
    let entries = run
        .entries
        .iter()
        .filter(|e| e.status == ArenaEntryStatus::Done)
        .map(|e| AnonymousScorecardEntry {
            model_name: sanitize_model_display_name(&e.model_name),
            quant: e.quant.trim().to_string(),
            file_size_gb: round_tenth(e.file_size_bytes as f64 / GIB as f64),
            backend: e.backend,
            engine_version: sanitize_model_display_name(&e.engine_version),
            load_time_ms: e.load_time_ms,
            ttft_ms: e.ttft_ms,
            prompt_tokens: e.prompt_tokens,
            completion_tokens: e.completion_tokens,
            prompt_tokens_per_sec: e.prompt_tokens_per_sec.map(round_tenth),
            decode_tokens_per_sec: e.decode_tokens_per_sec.map(round_tenth),
            peak_vram_mb: e.peak_vram_mb,
            peak_ram_mb: e.peak_ram_mb,
        })
        .collect();

    AnonymousHardwareScorecard {
        schema_version: ARENA_SCHEMA_VERSION.to_string(),
        generated_date: generated_date.trim().to_string(),
        openloka_version: run.hardware_summary.openloka_version.clone(),
        hardware: run.hardware_summary.clone(),
        max_tokens: run.max_tokens,
        thinking_budget: run.thinking_budget,
        entries,
        privacy_guarantee: ARENA_PRIVACY_GUARANTEE.to_string(),
    }
}

fn format_opt_f64(v: Option<f64>, suffix: &str) -> String {
    v.map(|x| format!("{x:.1}{suffix}")).unwrap_or_else(|| "—".to_string())
}

fn format_opt_ms(v: Option<u64>) -> String {
    v.map(|ms| {
        if ms >= 1000 {
            format!("{:.2}s", ms as f64 / 1000.0)
        } else {
            format!("{ms} ms")
        }
    })
    .unwrap_or_else(|| "—".to_string())
}

fn format_opt_mb(v: Option<u32>) -> String {
    v.map(|mb| format!("{mb} MiB")).unwrap_or_else(|| "—".to_string())
}

fn thinking_label(b: ThinkingBudget) -> &'static str {
    match b {
        ThinkingBudget::Auto => "auto",
        ThinkingBudget::Off => "off",
        ThinkingBudget::Concise => "concise",
        ThinkingBudget::Deep => "deep",
    }
}

fn backend_label(b: BackendKind) -> &'static str {
    match b {
        BackendKind::Cuda => "cuda",
        BackendKind::Vulkan => "vulkan",
        BackendKind::Rocm => "rocm",
        BackendKind::Metal => "metal",
        BackendKind::OpenVino => "openvino",
        BackendKind::Cpu => "cpu",
    }
}

/// Renders a clean GitHub-Flavored Markdown scorecard (zero emojis, zero PII).
pub fn render_scorecard_markdown(card: &AnonymousHardwareScorecard) -> String {
    render_scorecard_markdown_branded(card, &crate::commercial::BrandManifest::openloka_default())
}

/// Brand-aware Markdown scorecard renderer (hides OpenLoka branding on OEM white-label builds).
pub fn render_scorecard_markdown_branded(
    card: &AnonymousHardwareScorecard,
    brand: &crate::commercial::BrandManifest,
) -> String {
    let mut out = String::new();
    let hw = &card.hardware;
    let _ = writeln!(out, "## {} Anonymous Hardware Scorecard", brand.product_name);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- **Date**: {} | **{}**: `v{}` | **Schema**: `{}`",
        card.generated_date, brand.product_name, card.openloka_version, card.schema_version
    );
    let _ = writeln!(
        out,
        "- **System**: {} ({}) | **RAM**: {} GB",
        hw.os_family, hw.arch, hw.ram_total_gb
    );
    let _ = writeln!(
        out,
        "- **CPU**: {} ({} cores{})",
        hw.cpu_model,
        hw.cpu_physical_cores,
        hw.cpu_p_cores
            .map(|p| format!(", {p} P-cores"))
            .unwrap_or_default()
    );
    let _ = writeln!(
        out,
        "- **GPU**: {} ({}, {:.1} GB {})",
        hw.gpu_name,
        hw.gpu_vendor,
        hw.gpu_vram_gb,
        if hw.gpu_is_integrated { "UMA" } else { "VRAM" }
    );
    let _ = writeln!(
        out,
        "- **Run Settings**: max_tokens=`{}`, thinking=`{}`",
        card.max_tokens,
        thinking_label(card.thinking_budget)
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Model | Quant | Size | Backend | Load | TTFT | Prefill | Decode | Peak VRAM | Peak RAM |"
    );
    let _ = writeln!(
        out,
        "| :--- | :--- | ---: | :--- | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    for e in &card.entries {
        let safe_model = e.model_name.replace('|', "/");
        let _ = writeln!(
            out,
            "| {} | `{}` | {:.1} GB | `{}` | {} | {} | {} | **{}** | {} | {} |",
            safe_model,
            e.quant,
            e.file_size_gb,
            backend_label(e.backend),
            format_opt_ms(e.load_time_ms),
            format_opt_ms(e.ttft_ms),
            format_opt_f64(e.prompt_tokens_per_sec, " t/s"),
            format_opt_f64(e.decode_tokens_per_sec, " t/s"),
            format_opt_mb(e.peak_vram_mb),
            format_opt_mb(e.peak_ram_mb),
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "> {}", card.privacy_guarantee);
    out
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

/// Renders a crisp self-contained dark Bento SVG scorecard (960px wide, zero emojis, zero PII).
pub fn render_scorecard_svg(card: &AnonymousHardwareScorecard) -> String {
    render_scorecard_svg_branded(card, &crate::commercial::BrandManifest::openloka_default())
}

/// Brand-aware SVG scorecard renderer (hides GitHub footer link when `!brand.show_community_links`).
pub fn render_scorecard_svg_branded(
    card: &AnonymousHardwareScorecard,
    brand: &crate::commercial::BrandManifest,
) -> String {
    let width = 960u32;
    let inner_w = width - 72;
    let row_h = 62u32;
    let header_h = 158u32;
    let footer_h = 56u32;
    let rows = card.entries.len().max(1) as u32;
    let height = header_h + rows * row_h + footer_h;

    let max_decode = card
        .entries
        .iter()
        .filter_map(|e| e.decode_tokens_per_sec)
        .fold(0.0f64, f64::max)
        .max(1.0);

    let hw = &card.hardware;
    let gpu_line = format!(
        "{} ({:.1} GB {})",
        truncate_chars(&hw.gpu_name, 42),
        hw.gpu_vram_gb,
        if hw.gpu_is_integrated { "UMA" } else { "VRAM" }
    );
    let cpu_line = format!(
        "{} · {} GB RAM · {}",
        truncate_chars(&hw.cpu_model, 40),
        hw.ram_total_gb,
        hw.os_family
    );

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"##
    );
    let _ = writeln!(
        svg,
        r##"  <defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#0b101b"/><stop offset="100%" stop-color="#111827"/></linearGradient><linearGradient id="barFast" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#10b981"/><stop offset="100%" stop-color="#34d399"/></linearGradient><linearGradient id="barStd" x1="0" y1="0" x2="1" y2="0"><stop offset="0%" stop-color="#3b82f6"/><stop offset="100%" stop-color="#60a5fa"/></linearGradient></defs>"##
    );
    let _ = writeln!(
        svg,
        r##"  <rect width="{width}" height="{height}" rx="18" fill="url(#bg)" stroke="#1f2937" stroke-width="2"/>"##
    );
    let _ = writeln!(
        svg,
        r##"  <text x="36" y="46" fill="#f8fafc" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="22" font-weight="700">{} Hardware Scorecard</text>"##,
        xml_escape(&brand.product_name)
    );
    let _ = writeln!(
        svg,
        r##"  <text x="{}" y="44" text-anchor="end" fill="#94a3b8" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="13">v{} · {}</text>"##,
        width - 36,
        xml_escape(&card.openloka_version),
        xml_escape(&card.generated_date)
    );
    let _ = writeln!(
        svg,
        r##"  <rect x="36" y="66" width="{inner_w}" height="58" rx="12" fill="#0f172a" stroke="#1e293b" stroke-width="1"/>"##
    );
    let _ = writeln!(
        svg,
        r##"  <text x="54" y="90" fill="#e2e8f0" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="13" font-weight="600">{}</text>"##,
        xml_escape(&gpu_line)
    );
    let _ = writeln!(
        svg,
        r##"  <text x="54" y="111" fill="#94a3b8" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="12">{}</text>"##,
        xml_escape(&cpu_line)
    );
    let _ = writeln!(
        svg,
        r##"  <text x="{}" y="99" text-anchor="end" fill="#94a3b8" font-family="ui-monospace,Consolas,monospace" font-size="11">max_tokens={} · thinking={}</text>"##,
        width - 54,
        card.max_tokens,
        thinking_label(card.thinking_budget)
    );
    let _ = writeln!(
        svg,
        r##"  <text x="36" y="148" fill="#64748b" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="11" font-weight="600">MODEL / QUANT</text>"##
    );
    let _ = writeln!(
        svg,
        r##"  <text x="330" y="148" fill="#64748b" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="11" font-weight="600">DECODE SPEED (tok/s)</text>"##
    );
    let _ = writeln!(
        svg,
        r##"  <text x="{}" y="148" text-anchor="end" fill="#64748b" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="11" font-weight="600">TTFT · PREFILL · VRAM</text>"##,
        width - 52
    );

    if card.entries.is_empty() {
        let _ = writeln!(
            svg,
            r##"  <text x="{}" y="{}" text-anchor="middle" fill="#64748b" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="13">No completed entries to display.</text>"##,
            width / 2,
            header_h + 34
        );
    } else {
        for (idx, e) in card.entries.iter().enumerate() {
            let y = header_h + (idx as u32) * row_h;
            let decode = e.decode_tokens_per_sec.unwrap_or(0.0);
            let is_fastest = decode > 0.0 && (decode - max_decode).abs() < 0.05;
            let bar_track_w = 200.0;
            let bar_w = if decode > 0.0 {
                ((decode / max_decode) * bar_track_w).clamp(6.0, bar_track_w)
            } else {
                0.0
            };
            let fill = if is_fastest { "url(#barFast)" } else { "url(#barStd)" };
            let name_label = truncate_chars(&e.model_name, 30);
            let meta_label = format!(
                "{} · {:.1} GB · {}",
                e.quant,
                e.file_size_gb,
                backend_label(e.backend)
            );
            let stats_label = format!(
                "{} · {} · {}",
                format_opt_ms(e.ttft_ms),
                format_opt_f64(e.prompt_tokens_per_sec, " t/s"),
                format_opt_mb(e.peak_vram_mb)
            );

            let _ = writeln!(
                svg,
                r##"  <rect x="36" y="{}" width="{inner_w}" height="52" rx="10" fill="#111827" stroke="{}" stroke-width="1"/>"##,
                y,
                if is_fastest { "#10b98166" } else { "#1f2937" }
            );
            let _ = writeln!(
                svg,
                r##"  <text x="52" y="{}" fill="#f1f5f9" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="13" font-weight="600">{}</text>"##,
                y + 22,
                xml_escape(&name_label)
            );
            let _ = writeln!(
                svg,
                r##"  <text x="52" y="{}" fill="#94a3b8" font-family="ui-monospace,Consolas,monospace" font-size="11">{}</text>"##,
                y + 40,
                xml_escape(&meta_label)
            );
            let _ = writeln!(
                svg,
                r##"  <rect x="330" y="{}" width="200" height="10" rx="5" fill="#1e293b"/>"##,
                y + 21
            );
            if bar_w > 0.0 {
                let _ = writeln!(
                    svg,
                    r##"  <rect x="330" y="{}" width="{:.1}" height="10" rx="5" fill="{}"/>"##,
                    y + 21,
                    bar_w,
                    fill
                );
            }
            let _ = writeln!(
                svg,
                r##"  <text x="544" y="{}" fill="{}" font-family="ui-monospace,Consolas,monospace" font-size="12" font-weight="700">{}</text>"##,
                y + 30,
                if is_fastest { "#34d399" } else { "#e2e8f0" },
                xml_escape(&format_opt_f64(e.decode_tokens_per_sec, " t/s"))
            );
            let _ = writeln!(
                svg,
                r##"  <text x="{}" y="{}" text-anchor="end" fill="#94a3b8" font-family="ui-monospace,Consolas,monospace" font-size="11">{}</text>"##,
                width - 52,
                y + 30,
                xml_escape(&stats_label)
            );
        }
    }

    let footer_y = height - 22;
    let _ = writeln!(
        svg,
        r##"  <text x="36" y="{footer_y}" fill="#64748b" font-family="Inter,Segoe UI,system-ui,sans-serif" font-size="11">100% Local · Zero Telemetry · Zero PII (no prompts, outputs, paths, or host identifiers)</text>"##
    );
    if brand.show_community_links {
        let footer_url = brand
            .repository_url
            .as_deref()
            .unwrap_or("github.com/tradex-tech/openloka")
            .trim_start_matches("https://")
            .trim_start_matches("http://");
        let _ = writeln!(
            svg,
            r##"  <text x="{}" y="{footer_y}" text-anchor="end" fill="#64748b" font-family="ui-monospace,Consolas,monospace" font-size="11">{}</text>"##,
            width - 36,
            xml_escape(footer_url)
        );
    }
    let _ = writeln!(svg, "</svg>");
    svg
}

pub fn build_scorecard_bundle(run: &ArenaRun, generated_date: &str) -> ArenaScorecardBundle {
    build_scorecard_bundle_branded(
        run,
        generated_date,
        &crate::commercial::BrandManifest::openloka_default(),
    )
}

pub fn build_scorecard_bundle_branded(
    run: &ArenaRun,
    generated_date: &str,
    brand: &crate::commercial::BrandManifest,
) -> ArenaScorecardBundle {
    let scorecard = build_anonymous_scorecard(run, generated_date);
    let markdown = render_scorecard_markdown_branded(&scorecard, brand);
    let svg = render_scorecard_svg_branded(&scorecard, brand);
    ArenaScorecardBundle {
        scorecard,
        markdown,
        svg,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::GpuAdapter;

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11 Pro".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: (31.37 * GIB as f64) as u64,
            free_ram_bytes: 20 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: (17.88 * GIB as f64) as u64,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 1766900000000,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    #[test]
    fn validates_and_deduplicates_arena_requests() {
        let ok = validate_arena_request(&ArenaRunRequest {
            prompt: "Compare sorting".to_string(),
            system_prompt: None,
            model_ids: vec!["a".into(), "b".into(), "a".into(), " ".into()],
            max_tokens: 256,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
        })
        .expect("valid request");
        assert_eq!(ok, vec!["a", "b"]);

        assert!(validate_arena_request(&ArenaRunRequest {
            prompt: "   ".to_string(),
            system_prompt: None,
            model_ids: vec!["a".into()],
            max_tokens: 256,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
        })
        .is_err());

        assert!(validate_arena_request(&ArenaRunRequest {
            prompt: "hi".to_string(),
            system_prompt: None,
            model_ids: vec![],
            max_tokens: 256,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
        })
        .is_err());

        assert!(validate_arena_request(&ArenaRunRequest {
            prompt: "hi".to_string(),
            system_prompt: None,
            model_ids: (0..7).map(|i| format!("m{i}")).collect(),
            max_tokens: 256,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
        })
        .is_err());

        assert!(validate_arena_request(&ArenaRunRequest {
            prompt: "hi".to_string(),
            system_prompt: None,
            model_ids: vec!["m1".into()],
            max_tokens: 5000,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
        })
        .is_err());

        assert!(validate_arena_request(&ArenaRunRequest {
            prompt: "hi".to_string(),
            system_prompt: None,
            model_ids: vec!["m1".into()],
            max_tokens: 256,
            temperature: 2.5,
            thinking_budget: ThinkingBudget::Off,
        })
        .is_err());
    }

    #[test]
    fn anonymizes_and_rounds_hardware_spec() {
        let spec = build_anonymous_hardware_spec(&sample_hw(), "0.4.2", "Windows", "x86_64");
        assert_eq!(spec.ram_total_gb, 31);
        assert_eq!(spec.gpu_vendor, "Intel");
        assert!((spec.gpu_vram_gb - 18.0).abs() < 0.01);
        assert!(spec.gpu_is_integrated);
        assert_eq!(spec.cpu_p_cores, Some(6));
        assert_eq!(spec.hardware_class, HardwareClass::UnifiedMemoryIgpu);
    }

    #[test]
    fn scorecard_excludes_all_pii_prompts_outputs_paths_and_ids() {
        let spec = build_anonymous_hardware_spec(&sample_hw(), "0.4.2", "Windows", "x86_64");
        let run = ArenaRun {
            id: "run-secret-uuid-9999".to_string(),
            created_at: 1766900000123,
            prompt: "SECRET_PROMPT_ALPHA_DO_NOT_LEAK".to_string(),
            system_prompt: Some("SECRET_SYSTEM_OMEGA".to_string()),
            max_tokens: 512,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
            winner_model_id: Some("model-secret-uuid-1111".to_string()),
            hardware_summary: spec,
            entries: vec![
                ArenaEntry {
                    id: "entry-secret-1".to_string(),
                    run_id: "run-secret-uuid-9999".to_string(),
                    model_id: "model-secret-uuid-1111".to_string(),
                    model_name: r"C:\Users\alice\models\Qwen3-4B-Q4_K_M.gguf".to_string(),
                    quant: "Q4_K_M".to_string(),
                    file_size_bytes: (2.5 * GIB as f64) as u64,
                    backend: BackendKind::Vulkan,
                    engine_version: "b13733".to_string(),
                    status: ArenaEntryStatus::Done,
                    load_time_ms: Some(4200),
                    ttft_ms: Some(310),
                    prompt_tokens: Some(48),
                    completion_tokens: Some(128),
                    prompt_tokens_per_sec: Some(120.4),
                    decode_tokens_per_sec: Some(22.1),
                    duration_ms: Some(6100),
                    peak_vram_mb: Some(3400),
                    peak_ram_mb: Some(9800),
                    thinking_text: Some("SECRET_THINK_TEXT".to_string()),
                    output_text: "SECRET_OUTPUT_BETA".to_string(),
                    error_message: None,
                },
                ArenaEntry {
                    id: "entry-secret-2".to_string(),
                    run_id: "run-secret-uuid-9999".to_string(),
                    model_id: "model-secret-uuid-2222".to_string(),
                    model_name: "Failed-Model".to_string(),
                    quant: "Q8_0".to_string(),
                    file_size_bytes: 8 * GIB,
                    backend: BackendKind::Vulkan,
                    engine_version: "b13733".to_string(),
                    status: ArenaEntryStatus::Error,
                    load_time_ms: None,
                    ttft_ms: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    prompt_tokens_per_sec: None,
                    decode_tokens_per_sec: None,
                    duration_ms: None,
                    peak_vram_mb: None,
                    peak_ram_mb: None,
                    thinking_text: None,
                    output_text: "ERROR_OUTPUT_GAMMA".to_string(),
                    error_message: Some("C:\\Users\\alice\\secret.log OOM".to_string()),
                },
            ],
        };

        let bundle = build_scorecard_bundle(&run, "2026-12-28");
        assert_eq!(bundle.scorecard.entries.len(), 1);
        assert_eq!(bundle.scorecard.entries[0].model_name, "Qwen3-4B-Q4_K_M");

        for secret in [
            "SECRET_PROMPT_ALPHA_DO_NOT_LEAK",
            "SECRET_SYSTEM_OMEGA",
            "SECRET_OUTPUT_BETA",
            "SECRET_THINK_TEXT",
            "ERROR_OUTPUT_GAMMA",
            "alice",
            "C:\\Users",
            "run-secret-uuid-9999",
            "model-secret-uuid-1111",
            "entry-secret-1",
            "1766900000123",
            "Failed-Model",
        ] {
            assert!(!bundle.markdown.contains(secret), "markdown leaked {secret}");
            assert!(!bundle.svg.contains(secret), "svg leaked {secret}");
            assert!(!bundle.scorecard.entries[0].model_name.contains(secret));
        }
    }

    #[test]
    fn escapes_xml_characters_in_svg() {
        let mut spec = build_anonymous_hardware_spec(&sample_hw(), "0.4.2", "Windows", "x86_64");
        spec.gpu_name = "Arc <140T> & \"Pro\"".to_string();
        let run = ArenaRun {
            id: "r1".to_string(),
            created_at: 1,
            prompt: "test".to_string(),
            system_prompt: None,
            max_tokens: 128,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
            winner_model_id: None,
            hardware_summary: spec,
            entries: vec![ArenaEntry {
                id: "e1".to_string(),
                run_id: "r1".to_string(),
                model_id: "m1".to_string(),
                model_name: "Model <A&B> \"Q4\"".to_string(),
                quant: "Q4_K_M".to_string(),
                file_size_bytes: 2 * GIB,
                backend: BackendKind::Vulkan,
                engine_version: "b1".to_string(),
                status: ArenaEntryStatus::Done,
                load_time_ms: Some(1000),
                ttft_ms: Some(200),
                prompt_tokens: Some(12),
                completion_tokens: Some(50),
                prompt_tokens_per_sec: Some(60.0),
                decode_tokens_per_sec: Some(20.0),
                duration_ms: Some(2700),
                peak_vram_mb: Some(2000),
                peak_ram_mb: Some(5000),
                thinking_text: None,
                output_text: "ok".to_string(),
                error_message: None,
            }],
        };
        let svg = render_scorecard_svg(&build_anonymous_scorecard(&run, "2026-12-28"));
        assert!(svg.starts_with("<svg "));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("Arc &lt;140T&gt; &amp; &quot;Pro&quot;"));
        assert!(svg.contains("Model &lt;A&amp;B&gt; &quot;Q4&quot;"));

        let mut oem = crate::commercial::BrandManifest::openloka_default();
        oem.brand_id = "partner-ai".to_string();
        oem.product_name = "Partner AI Studio".to_string();
        oem.show_community_links = false;
        let oem = oem.normalized();
        let branded = build_scorecard_bundle_branded(&run, "2026-12-28", &oem);
        assert!(branded.markdown.contains("Partner AI Studio"));
        assert!(!branded.markdown.contains("OpenLoka"));
        assert!(branded.svg.contains("Partner AI Studio Hardware Scorecard"));
        assert!(!branded.svg.contains("OpenLoka"));
        assert!(!branded.svg.contains("github.com/tradex-tech/openloka"));
    }

    #[test]
    fn sanitize_model_display_name_strips_paths_and_gguf() {
        assert_eq!(
            sanitize_model_display_name(r"D:\models\sub\gemma-4-26B-A4B.gguf"),
            "gemma-4-26B-A4B"
        );
        assert_eq!(
            sanitize_model_display_name("/home/user/Qwen3-4B.GGUF"),
            "Qwen3-4B"
        );
        assert_eq!(sanitize_model_display_name("   "), "local-model");
    }

    #[test]
    fn default_presets_are_valid() {
        let presets = default_arena_presets();
        assert_eq!(presets.len(), 4);
        for p in presets {
            let res = validate_arena_request(&ArenaRunRequest {
                prompt: p.prompt,
                system_prompt: None,
                model_ids: vec!["m1".to_string()],
                max_tokens: p.recommended_max_tokens,
                temperature: 0.2,
                thinking_budget: ThinkingBudget::Off,
            });
            assert!(res.is_ok());
        }
    }
}
