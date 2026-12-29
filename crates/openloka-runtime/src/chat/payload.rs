use std::sync::Arc;

use openloka_core::{
    AppError, ChatImageAttachment, ModelProfile, SamplingOverrides,
};
use serde_json::{json, Value};
use sysinfo::System;

use crate::events::EventSink;
use crate::hardware::query_primary_gpu_vram_usage;

pub(super) const MAX_IMAGES_PER_MESSAGE: usize = 4;
pub(super) const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

pub(super) fn validate_chat_images(images: &[ChatImageAttachment]) -> Result<(), AppError> {
    if images.len() > MAX_IMAGES_PER_MESSAGE {
        return Err(AppError::InvalidArgument(format!(
            "At most {MAX_IMAGES_PER_MESSAGE} images can be attached per message"
        )));
    }
    for img in images {
        let url = img.data_url.trim();
        if !url.starts_with("data:image/") {
            return Err(AppError::InvalidArgument(
                "Image attachments must use a valid image data URL".to_string(),
            ));
        }
        let approx_bytes = if let Some((_, b64)) = url.split_once(";base64,") {
            (b64.len() * 3) / 4
        } else {
            url.len()
        };
        if approx_bytes > MAX_IMAGE_BYTES {
            return Err(AppError::InvalidArgument(
                "Image attachment exceeds the 8 MiB limit".to_string(),
            ));
        }
    }
    Ok(())
}

pub(super) fn build_openai_message_content(
    text: &str,
    attachments: &[ChatImageAttachment],
    supports_vision: bool,
) -> Value {
    if !supports_vision || attachments.is_empty() {
        return json!(text);
    }
    // Always place image_url parts BEFORE text so VLM KV prefix cache stays warm
    // across paste-time background prefill and subsequent question edits (53×+ TTFT gain).
    let mut parts = Vec::with_capacity(attachments.len() + usize::from(!text.is_empty()));
    for att in attachments {
        parts.push(json!({
            "type": "image_url",
            "image_url": { "url": att.data_url },
        }));
    }
    if !text.is_empty() {
        parts.push(json!({ "type": "text", "text": text }));
    }
    Value::Array(parts)
}


pub(super) fn build_openai_tools_payload(tools: &[openloka_core::McpToolInfo]) -> Vec<Value> {
    // Sort deterministically by qualified_name so MCP server connect order never busts KV prefix cache.
    let mut sorted: Vec<&openloka_core::McpToolInfo> = tools.iter().collect();
    sorted.sort_by(|a, b| a.qualified_name.cmp(&b.qualified_name));
    sorted
        .into_iter()
        .map(|tool| {
            let params: Value = serde_json::from_str(&tool.input_schema_json)
                .unwrap_or_else(|_| json!({ "type": "object", "properties": {} }));
            json!({
                "type": "function",
                "function": {
                    "name": tool.qualified_name,
                    "description": tool.description,
                    "parameters": params,
                }
            })
        })
        .collect()
}

pub(super) fn apply_sampling_overrides(
    base: &ModelProfile,
    overrides: Option<&SamplingOverrides>,
) -> ModelProfile {
    let mut p = base.clone();
    if let Some(ov) = overrides {
        if let Some(v) = ov.temperature {
            p.temperature = v;
        }
        if let Some(v) = ov.top_p {
            p.top_p = v;
        }
        if let Some(v) = ov.top_k {
            p.top_k = v;
        }
        if let Some(v) = ov.min_p {
            p.min_p = v;
        }
        if let Some(v) = ov.repeat_penalty {
            p.repeat_penalty = v;
        }
        if let Some(v) = ov.strip_history_thinking {
            p.strip_history_thinking = v;
        }
    }
    p
}

pub(super) fn make_auto_title(content: &str) -> String {
    let single_line: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = single_line.chars();
    let prefix: String = chars.by_ref().take(42).collect();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}


pub(crate) fn sample_memory(sys: &mut System, peak_ram_mb: &mut u32, peak_vram_mb: &mut Option<u32>) {
    sys.refresh_memory();
    let ram_mb = (sys.used_memory() / (1024 * 1024)) as u32;
    if ram_mb > *peak_ram_mb {
        *peak_ram_mb = ram_mb;
    }
    if let Some((used_bytes, _budget)) = query_primary_gpu_vram_usage() {
        let vram_mb = (used_bytes / (1024 * 1024)) as u32;
        *peak_vram_mb = Some(peak_vram_mb.map_or(vram_mb, |prev| prev.max(vram_mb)));
    }
}

pub(super) fn emit_chat_error(sink: &Arc<dyn EventSink>, request_id: &str, err: AppError) {
    sink.emit_json(
        "chat://error",
        json!({ "requestId": request_id, "error": err.to_payload() }),
    );
}

