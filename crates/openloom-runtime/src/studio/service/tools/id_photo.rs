use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use image::RgbaImage;
use openloom_core::{
    compute_print_sheet_layout, find_id_photo_preset, AppError, IdPhotoPresetSpec, IdPhotoRequest,
    StudioOperation, ID_PHOTO_DEFAULT_GAP_MM,
};
use serde_json::json;

use crate::events::EventSink;
use crate::store::Store;
use crate::studio::id_photo::{is_already_transparent, render_id_photo, render_print_sheet};
use crate::studio::image_ops::encode_image_bytes;
use crate::studio::onnx_bg::run_remove_background;
use crate::studio::onnx_runtime::resolve_onnx_dir;

use super::super::StudioService;
use super::{load_asset_rgba, spawn_single_asset_job};

#[allow(clippy::too_many_arguments)]
async fn prepare_id_photo_tile(
    svc: &StudioService,
    store: &Store,
    src: RgbaImage,
    preset: &IdPhotoPresetSpec,
    req: &IdPhotoRequest,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<RgbaImage, AppError> {
    let cutout = if !req.skip_bg_remove.unwrap_or(false) && !is_already_transparent(&src) {
        let mirror = svc.default_mirror(store);
        let token = svc.hf_token(store);
        let onnx_dir = resolve_onnx_dir();
        run_remove_background(&onnx_dir, &src, mirror, token.as_deref(), job_id, sink).await?
    } else {
        src
    };
    if cancel.load(Ordering::SeqCst) {
        return Err(AppError::Internal("Cancelled".to_string()));
    }

    let req_render = req.clone();
    let preset_render = preset.clone();
    tokio::task::spawn_blocking(move || render_id_photo(&cutout, &preset_render, &req_render))
        .await
        .map_err(|e| AppError::Internal(format!("ID photo render task panicked: {e}")))?
}

impl StudioService {
    /// Generates a 300 DPI ID photo locally (reusing `RMBG-1.4` ONNX when source is opaque).
    /// Lightweight ONNX / pure Rust: never unloads resident LLM or `sd-server` instances.
    pub async fn start_generate_id_photo(
        &self,
        store: Store,
        asset_id: String,
        req: IdPhotoRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        spawn_single_asset_job(self, sink, move |svc, jid, cancel, s| async move {
            let start = Instant::now();
            let preset = find_id_photo_preset(&req.preset_id).ok_or_else(|| {
                AppError::InvalidArgument(format!("Unknown ID photo preset: {}", req.preset_id))
            })?;
            let parent = store.get_studio_asset(&asset_id)?;
            let src = load_asset_rgba(Path::new(&parent.file_path))?;
            let out_img =
                prepare_id_photo_tile(&svc, &store, src, &preset, &req, &cancel, &jid, &s).await?;
            let (bytes, _) = encode_image_bytes(&out_img, "png", 100)?;
            let params_json = json!({
                "tool": "id_photo",
                "presetId": preset.id,
                "bgHex": req.bg_hex,
                "widthPx": preset.width_px,
                "heightPx": preset.height_px,
                "dpi": preset.dpi,
                "zoom": req.zoom.unwrap_or(1.0),
                "offsetX": req.offset_x.unwrap_or(0.0),
                "offsetY": req.offset_y.unwrap_or(0.0),
            })
            .to_string();
            svc.save_new_asset(
                &store,
                parent.collection_id.as_deref(),
                Some(&parent),
                StudioOperation::QuickEdit,
                &bytes,
                "png",
                None,
                None,
                None,
                None,
                &params_json,
                Some(start.elapsed().as_millis() as i64),
            )
        })
        .await
    }

    /// Exports a 4x6-inch 300 DPI ID photo print sheet with subtle borders and crop marks.
    /// Reuses the current image directly if it is already an `id_photo` of the requested preset;
    /// otherwise runs cutout + ID photo framing automatically in one step.
    pub async fn start_export_id_photo_sheet(
        &self,
        store: Store,
        asset_id: String,
        req: IdPhotoRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        spawn_single_asset_job(self, sink, move |svc, jid, cancel, s| async move {
            let start = Instant::now();
            let preset = find_id_photo_preset(&req.preset_id).ok_or_else(|| {
                AppError::InvalidArgument(format!("Unknown ID photo preset: {}", req.preset_id))
            })?;
            let parent = store.get_studio_asset(&asset_id)?;
            let src = load_asset_rgba(Path::new(&parent.file_path))?;

            let already_id_photo = parent.width == preset.width_px
                && parent.height == preset.height_px
                && serde_json::from_str::<serde_json::Value>(&parent.params_json)
                    .ok()
                    .and_then(|v| v.get("tool").and_then(|t| t.as_str()).map(|st| st == "id_photo"))
                    .unwrap_or(false);

            let tile = if already_id_photo {
                src
            } else {
                prepare_id_photo_tile(&svc, &store, src, &preset, &req, &cancel, &jid, &s).await?
            };

            let layout = compute_print_sheet_layout(
                preset.width_px,
                preset.height_px,
                preset.dpi,
                ID_PHOTO_DEFAULT_GAP_MM,
            );
            let layout_render = layout.clone();
            let sheet =
                tokio::task::spawn_blocking(move || render_print_sheet(&tile, &layout_render))
                    .await
                    .map_err(|e| {
                        AppError::Internal(format!("Print sheet render task panicked: {e}"))
                    })?;

            let (bytes, _) = encode_image_bytes(&sheet, "png", 100)?;
            let params_json = json!({
                "tool": "id_photo_sheet",
                "presetId": preset.id,
                "bgHex": req.bg_hex,
                "cols": layout.cols,
                "rows": layout.rows,
                "count": layout.cells.len(),
                "sheetWidth": layout.sheet_width,
                "sheetHeight": layout.sheet_height,
                "dpi": preset.dpi,
            })
            .to_string();
            svc.save_new_asset(
                &store,
                parent.collection_id.as_deref(),
                Some(&parent),
                StudioOperation::QuickEdit,
                &bytes,
                "png",
                None,
                None,
                None,
                None,
                &params_json,
                Some(start.elapsed().as_millis() as i64),
            )
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use tokio::sync::Mutex;
    use uuid::Uuid;

    struct CaptureSink {
        events: Mutex<Vec<(String, serde_json::Value)>>,
    }

    impl EventSink for CaptureSink {
        fn emit_json(&self, event: &str, payload: serde_json::Value) {
            if let Ok(mut guard) = self.events.try_lock() {
                guard.push((event.to_string(), payload));
            }
        }
    }

    #[tokio::test]
    async fn studio_service_id_photo_and_sheet_roundtrip_in_sqlite() {
        let root = std::env::temp_dir().join(format!(
            "openloom_id_photo_svc_test_{}",
            Uuid::new_v4().simple()
        ));
        let store = Store::open_in_memory().unwrap();
        store
            .set_setting("studio_root", &json!(root.to_string_lossy()))
            .unwrap();
        let svc = StudioService::new();
        let sink_impl = Arc::new(CaptureSink {
            events: Mutex::new(Vec::new()),
        });
        let sink: Arc<dyn EventSink> = sink_impl.clone();

        // Synthetic transparent portrait cutout skips ONNX automatically.
        let mut img = RgbaImage::from_pixel(400, 500, Rgba([0, 0, 0, 0]));
        for y in 60..500 {
            for x in 100..300 {
                img.put_pixel(x, y, Rgba([220, 180, 150, 255]));
            }
        }
        let (png, _) = encode_image_bytes(&img, "png", 100).unwrap();
        let source = svc
            .save_new_asset(
                &store,
                None,
                None,
                StudioOperation::Import,
                &png,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                None,
            )
            .unwrap();

        let req = IdPhotoRequest {
            preset_id: "tw_2inch_head".to_string(),
            bg_hex: "#2563EB".to_string(),
            zoom: Some(1.0),
            offset_x: Some(0.0),
            offset_y: Some(0.0),
            skip_bg_remove: Some(false),
        };
        let j1 = svc
            .start_generate_id_photo(store.clone(), source.id.clone(), req.clone(), Arc::clone(&sink))
            .await;

        let mut single_id = None;
        for _ in 0..100 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            let events = sink_impl.events.lock().await;
            if let Some((_, payload)) = events
                .iter()
                .find(|(ev, p)| ev == "studio://job-done" && p["jobId"] == j1)
            {
                single_id = payload["assets"][0]["id"].as_str().map(String::from);
                break;
            }
        }
        let single = store.get_studio_asset(&single_id.expect("id_photo job finished")).unwrap();
        assert_eq!((single.width, single.height), (413, 531));
        assert!(single.params_json.contains(r#""tool":"id_photo""#));
        assert_eq!(single.session_id, source.session_id);

        let j2 = svc
            .start_export_id_photo_sheet(store.clone(), single.id.clone(), req, Arc::clone(&sink))
            .await;
        let mut sheet_id = None;
        for _ in 0..100 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            let events = sink_impl.events.lock().await;
            if let Some((_, payload)) = events
                .iter()
                .find(|(ev, p)| ev == "studio://job-done" && p["jobId"] == j2)
            {
                sheet_id = payload["assets"][0]["id"].as_str().map(String::from);
                break;
            }
        }
        let sheet = store.get_studio_asset(&sheet_id.expect("sheet job finished")).unwrap();
        assert_eq!((sheet.width, sheet.height), (1800, 1200));
        assert!(sheet.params_json.contains(r#""tool":"id_photo_sheet""#));
        assert!(sheet.params_json.contains(r#""count":8"#));
        assert_eq!(sheet.session_id, source.session_id);

        let _ = std::fs::remove_dir_all(&root);
    }
}
