use std::path::Path;

use openloom_core::acceleration::HardwareClass;
use openloom_core::gguf::parse_gguf_file;
use openloom_core::{
    classify_drafter_method, match_compatible_drafters_for_hardware, DraftCandidateInput,
    DraftPairCandidate, GgufMetadata,
};

use crate::store::Store;

/// Discovers compatible local speculative-decoding drafters for a target model
/// without hardware-class gating.
pub fn find_compatible_drafters_for_model(
    store: &Store,
    target: &GgufMetadata,
) -> Vec<DraftPairCandidate> {
    find_compatible_drafters_for_model_with_hw(store, target, None)
}

/// Discovers compatible local speculative-decoding drafters gated by `HardwareClass`.
///
/// Inspects both indexed `models` in SQLite and auxiliary drafter GGUFs (`dflash`, `eagle3`,
/// `mtp`) located in `managed_models_dir` (up to 1 subdirectory deep).
pub fn find_compatible_drafters_for_model_with_hw(
    store: &Store,
    target: &GgufMetadata,
    hw_class: Option<HardwareClass>,
) -> Vec<DraftPairCandidate> {
    let mut candidates: Vec<DraftCandidateInput> = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    if let Ok(models) = store.list_models() {
        for rec in models {
            let norm = rec.path.replace('\\', "/").to_ascii_lowercase();
            if !seen_paths.insert(norm) {
                continue;
            }
            let meta = match rec.metadata {
                Some(m) => Some(m),
                None => parse_gguf_file(Path::new(&rec.path)).ok(),
            };
            if let Some(m) = meta {
                candidates.push(DraftCandidateInput {
                    path: rec.path,
                    display_name: rec.display_name,
                    architecture: m.architecture,
                    tokenizer_model: m.tokenizer_model,
                    vocab_size: m.vocab_size,
                    size_bytes: m.total_file_bytes,
                });
            }
        }
    }

    if let Ok(managed_dir) = store.get_managed_models_dir() {
        scan_dir_for_aux_drafters(&managed_dir, 0, false, &mut seen_paths, &mut candidates);
    }
    let drafters_dir = crate::engine::llm_accelerators::resolve_llm_drafters_dir();
    if drafters_dir.exists() {
        scan_dir_for_aux_drafters(&drafters_dir, 0, true, &mut seen_paths, &mut candidates);
    }

    match_compatible_drafters_for_hardware(target, &candidates, hw_class)
}

fn scan_dir_for_aux_drafters(
    dir: &Path,
    depth: usize,
    allow_standalone_drafters: bool,
    seen_paths: &mut std::collections::HashSet<String>,
    out: &mut Vec<DraftCandidateInput>,
) {
    if depth > 1 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth == 0 {
                let is_drafters_subdir = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("drafters"));
                scan_dir_for_aux_drafters(
                    &path,
                    depth + 1,
                    allow_standalone_drafters || is_drafters_subdir,
                    seen_paths,
                    out,
                );
            }
            continue;
        }
        let is_gguf = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
        if !is_gguf {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        if !allow_standalone_drafters && classify_drafter_method(&path_str, "").is_none() {
            continue;
        }
        let norm = path_str.replace('\\', "/").to_ascii_lowercase();
        if !seen_paths.insert(norm) {
            continue;
        }
        if let Ok(meta) = parse_gguf_file(&path) {
            let display_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("drafter")
                .to_string();
            out.push(DraftCandidateInput {
                path: path_str,
                display_name,
                architecture: meta.architecture,
                tokenizer_model: meta.tokenizer_model,
                vocab_size: meta.vocab_size,
                size_bytes: meta.total_file_bytes,
            });
        }
    }
}
