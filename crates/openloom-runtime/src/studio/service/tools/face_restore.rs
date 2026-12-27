use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use openloom_core::{AppError, FaceRestoreRequest, StudioOperation};
use serde_json::json;
use uuid::Uuid;

use crate::events::EventSink;
use crate::store::Store;
use crate::studio::face_restore::run_face_restore;
use crate::studio::image_ops::encode_image_bytes;
use crate::studio::onnx_runtime::resolve_onnx_dir;
use crate::studio::upscale::{resolve_realesrgan_dir, run_upscale_image, UpscalePreset};

use super::super::StudioService;
use super::{load_asset_rgba, spawn_single_asset_job};

impl StudioService {
    /// Restores detected faces using local YuNet + GFPGAN v1.4 ONNX, optionally chaining 2x Real-ESRGAN.
    /// Lightweight ONNX: never unloads resident LLM or `sd-server`.
    pub async fn start_face_restore(
        &self,
        store: Store,
        req: FaceRestoreRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        spawn_single_asset_job(self, sink, move |svc, jid, cancel, s| async move {
            let start = Instant::now();
            let parent = store.get_studio_asset(&req.asset_id)?;
            let src = load_asset_rgba(Path::new(&parent.file_path))?;
            let mirror = svc.default_mirror(&store);
            let token = svc.hf_token(&store);
            let onnx_dir = resolve_onnx_dir();

            let (restored, face_count) = run_face_restore(
                &onnx_dir,
                &src,
                req.strength,
                mirror,
                token.as_deref(),
                &jid,
                &s,
            )
            .await?;

            if cancel.load(Ordering::SeqCst) {
                return Err(AppError::Internal("Cancelled".to_string()));
            }

            let (final_bytes, upscaled) = if req.upscale_after {
                let tmp_dir = std::env::temp_dir().join("openloom_face_upscale");
                fs::create_dir_all(&tmp_dir)?;
                let tmp_in = tmp_dir.join(format!("{}_in.png", Uuid::new_v4()));
                let tmp_out = tmp_dir.join(format!("{}_out.png", Uuid::new_v4()));
                restored
                    .save(&tmp_in)
                    .map_err(|e| AppError::Io(e.to_string()))?;

                let preset = UpscalePreset::from_str_lossy(
                    req.upscale_preset.as_deref().unwrap_or("photo"),
                );
                let res = run_upscale_image(
                    &resolve_realesrgan_dir(),
                    &tmp_in,
                    &tmp_out,
                    2,
                    preset,
                    &cancel,
                    &jid,
                    &s,
                )
                .await;
                let _ = fs::remove_file(&tmp_in);
                res?;
                let bytes = fs::read(&tmp_out)?;
                let _ = fs::remove_file(&tmp_out);
                (bytes, true)
            } else {
                let (bytes, _) = encode_image_bytes(&restored, "png", 100)?;
                (bytes, false)
            };

            let params_json = json!({
                "tool": "face_restore",
                "model": "gfpgan-1.4",
                "strength": req.strength,
                "faces": face_count,
                "upscaleAfter": upscaled,
            })
            .to_string();

            svc.save_new_asset(
                &store,
                parent.collection_id.as_deref(),
                Some(&parent),
                StudioOperation::QuickEdit,
                &final_bytes,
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
