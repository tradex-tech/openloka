use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloka_core::AppError;
use serde_json::json;
use tokio::sync::Mutex;

use crate::events::EventSink;
use crate::studio::sdcpp::{SdCppInvocation, SdJobContext};

use super::args::{
    build_sd_server_prompt_with_extra_args, build_sdcpp_v1_img_gen_payload,
    decode_completed_job_image, parse_b64_image_response, push_multipart_field,
    push_multipart_file,
};
use super::{emit_runtime_status, SdServerManager};

impl SdServerManager {
    /// Runs an image edit / reference-guided edit via the warm resident `sd-server`
    /// `/v1/images/edits` multipart endpoint (or `/sdcpp/v1/img_gen` async queue when available).
    #[allow(clippy::too_many_arguments)]
    pub async fn edit_image(
        &self,
        binary_path: &Path,
        model_id: &str,
        model_name: &str,
        inv: &SdCppInvocation,
        idle_ttl_secs: Option<u64>,
        cancel: &Arc<AtomicBool>,
        job_id: &str,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Vec<u8>, AppError> {
        let mut image_paths: Vec<&Path> = Vec::new();
        if let Some(init) = inv.init_image.as_deref() {
            image_paths.push(init);
        }
        for r in &inv.reference_images {
            image_paths.push(r.as_path());
        }
        if image_paths.is_empty() {
            return Err(AppError::InvalidArgument(
                "sd-server edit_image requires at least one init or reference image".to_string(),
            ));
        }

        let boundary = format!("----OpenLokaBoundary{}", uuid::Uuid::new_v4().simple());
        let mut body = Vec::new();
        let prompt_env = build_sd_server_prompt_with_extra_args(inv);
        let size = format!("{}x{}", inv.width.max(64), inv.height.max(64));

        push_multipart_field(&mut body, &boundary, "prompt", &prompt_env);
        push_multipart_field(&mut body, &boundary, "size", &size);
        push_multipart_field(&mut body, &boundary, "n", "1");
        push_multipart_field(&mut body, &boundary, "response_format", "b64_json");

        for path in &image_paths {
            let bytes = tokio::fs::read(path)
                .await
                .map_err(|e| AppError::Io(format!("Failed reading edit input image: {e}")))?;
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("image.png");
            let field_name = if image_paths.len() > 1 {
                "image[]"
            } else {
                "image"
            };
            push_multipart_file(&mut body, &boundary, field_name, filename, "image/png", &bytes);
        }

        if let Some(mask_path) = inv.mask_image.as_deref() {
            let mask_bytes = tokio::fs::read(mask_path)
                .await
                .map_err(|e| AppError::Io(format!("Failed reading edit mask image: {e}")))?;
            push_multipart_file(
                &mut body,
                &boundary,
                "mask",
                "mask.png",
                "image/png",
                &mask_bytes,
            );
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

        let client = self.client.clone();

        self.execute_image_request(
            binary_path,
            model_id,
            model_name,
            inv,
            idle_ttl_secs,
            cancel,
            job_id,
            1,
            1,
            "EDIT",
            move |port| {
                let url = format!("http://127.0.0.1:{port}/v1/images/edits");
                client
                    .post(&url)
                    .header(
                        reqwest::header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(body)
            },
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_image_request<B>(
        &self,
        binary_path: &Path,
        model_id: &str,
        model_name: &str,
        inv: &SdCppInvocation,
        idle_ttl_secs: Option<u64>,
        cancel: &Arc<AtomicBool>,
        job_id: &str,
        batch_item_index: usize,
        batch_item_total: usize,
        op_label: &'static str,
        build_req: B,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Vec<u8>, AppError>
    where
        B: FnOnce(u16) -> reqwest::RequestBuilder,
    {
        sink.emit_json(
            "studio://job-progress",
            json!({
                "jobId": job_id,
                "phase": "loading_model",
                "currentStep": 0,
                "totalSteps": inv.steps,
                "percent": 5.0,
                "itemIndex": batch_item_index,
                "itemTotal": batch_item_total,
            }),
        );

        let (active_port, job_ctx, log_buf) = self
            .ensure_started(
                binary_path,
                model_id,
                model_name,
                inv,
                idle_ttl_secs,
                cancel,
                sink,
            )
            .await?;

        let supports_async_cancel = self
            .inner
            .lock()
            .await
            .as_ref()
            .is_some_and(|srv| srv.capabilities.cancel_generating);

        self.in_flight.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = job_ctx.lock() {
            *g = Some(SdJobContext {
                job_id: job_id.to_string(),
                batch_item_index,
                batch_item_total,
            });
        }
        emit_runtime_status(sink, &self.status().await);

        let req_start = Instant::now();
        let result = if supports_async_cancel {
            drop(build_req);
            self.execute_async_job_request(
                active_port,
                inv,
                model_name,
                op_label,
                cancel,
                &log_buf,
                sink,
            )
            .await
        } else {
            let req = build_req(active_port);
            let req_fut = req.send();
            tokio::pin!(req_fut);
            let cancel_flag = Arc::clone(cancel);
            let cancel_fut = async move {
                while !cancel_flag.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
            };

            tokio::select! {
                _ = cancel_fut => {
                    let interrupted = self.try_interrupt_in_flight(active_port, &mut req_fut).await;
                    if !interrupted {
                        self.unload(Some(sink)).await;
                    }
                    Err(AppError::Internal("Cancelled".to_string()))
                }
                resp = &mut req_fut => {
                    match resp {
                        Ok(r) => {
                            if !r.status().is_success() {
                                let status = r.status();
                                let txt = r.text().await.unwrap_or_default();
                                let tail = log_buf.lock().await.join(" | ");
                                Err(AppError::EngineStartFailed(format!(
                                    "sd-server returned HTTP {status}: {txt} ({tail})"
                                )))
                            } else {
                                let decoded = parse_b64_image_response(r).await?;
                                tracing::info!(
                                    op = op_label,
                                    model = %model_name,
                                    width = inv.width,
                                    height = inv.height,
                                    steps = inv.steps,
                                    elapsed_ms = req_start.elapsed().as_millis() as u64,
                                    "sd-server request completed"
                                );
                                Ok(decoded)
                            }
                        }
                        Err(e) => Err(AppError::EngineStartFailed(format!("sd-server HTTP failed: {e}"))),
                    }
                }
            }
        };

        if let Ok(mut g) = job_ctx.lock() {
            *g = None;
        }
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        if let Some(srv) = self.inner.lock().await.as_mut() {
            srv.last_activity = Instant::now();
        }
        emit_runtime_status(sink, &self.status().await);
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_async_job_request(
        &self,
        port: u16,
        inv: &SdCppInvocation,
        model_name: &str,
        op_label: &'static str,
        cancel: &Arc<AtomicBool>,
        log_buf: &Arc<Mutex<Vec<String>>>,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Vec<u8>, AppError> {
        let req_start = Instant::now();
        let payload = build_sdcpp_v1_img_gen_payload(inv)?;
        let submit_url = format!("http://127.0.0.1:{port}/sdcpp/v1/img_gen");
        let resp = self
            .client
            .post(&submit_url)
            .json(&payload)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| {
                AppError::EngineStartFailed(format!("sd-server /sdcpp/v1/img_gen failed: {e}"))
            })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            let tail = log_buf.lock().await.join(" | ");
            return Err(AppError::EngineStartFailed(format!(
                "sd-server /sdcpp/v1/img_gen returned HTTP {status}: {txt} ({tail})"
            )));
        }
        let submit_val: serde_json::Value = resp.json().await.map_err(|e| {
            AppError::EngineStartFailed(format!("Invalid sd-server job JSON: {e}"))
        })?;
        let sd_job_id = submit_val
            .get("id")
            .or_else(|| submit_val.get("job_id"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                AppError::EngineStartFailed("sd-server job response missing id".to_string())
            })?
            .to_string();

        let poll_url = format!("http://127.0.0.1:{port}/sdcpp/v1/jobs/{sd_job_id}");
        let cancel_url = format!("{poll_url}/cancel");

        loop {
            if cancel.load(Ordering::SeqCst) {
                let cancel_start = Instant::now();
                let _ = self
                    .client
                    .post(&cancel_url)
                    .timeout(Duration::from_millis(1500))
                    .send()
                    .await;
                let cancel_deadline = Instant::now() + Duration::from_secs(4);
                let mut cancelled_cleanly = false;
                while Instant::now() < cancel_deadline {
                    if let Ok(r) = self
                        .client
                        .get(&poll_url)
                        .timeout(Duration::from_millis(800))
                        .send()
                        .await
                    {
                        if let Ok(jv) = r.json::<serde_json::Value>().await {
                            let st = jv.get("status").and_then(|v| v.as_str()).unwrap_or("");
                            if !matches!(
                                st,
                                "queued" | "pending" | "running" | "generating" | "cancelling"
                            ) {
                                cancelled_cleanly = true;
                                break;
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                tracing::info!(
                    sd_job_id = %sd_job_id,
                    cancel_ms = cancel_start.elapsed().as_millis() as u64,
                    cancelled_cleanly,
                    "sd-server async job cancelled"
                );
                if !cancelled_cleanly {
                    self.unload(Some(sink)).await;
                }
                return Err(AppError::Internal("Cancelled".to_string()));
            }

            tokio::time::sleep(Duration::from_millis(120)).await;
            let poll_resp = self
                .client
                .get(&poll_url)
                .timeout(Duration::from_secs(5))
                .send()
                .await
                .map_err(|e| {
                    AppError::EngineStartFailed(format!("sd-server job poll failed: {e}"))
                })?;
            if !poll_resp.status().is_success() {
                let status = poll_resp.status();
                let txt = poll_resp.text().await.unwrap_or_default();
                return Err(AppError::EngineStartFailed(format!(
                    "sd-server job poll HTTP {status}: {txt}"
                )));
            }
            let job_val: serde_json::Value = poll_resp.json().await.map_err(|e| {
                AppError::EngineStartFailed(format!("Invalid sd-server poll JSON: {e}"))
            })?;
            match job_val.get("status").and_then(|v| v.as_str()).unwrap_or("") {
                "queued" | "pending" | "running" | "generating" | "cancelling" => continue,
                "completed" => {
                    let decoded = decode_completed_job_image(&job_val)?;
                    tracing::info!(
                        op = op_label,
                        model = %model_name,
                        width = inv.width,
                        height = inv.height,
                        steps = inv.steps,
                        elapsed_ms = req_start.elapsed().as_millis() as u64,
                        "sd-server async job completed"
                    );
                    return Ok(decoded);
                }
                "cancelled" => return Err(AppError::Internal("Cancelled".to_string())),
                other => {
                    let msg = job_val
                        .get("error")
                        .and_then(|e| {
                            e.get("message")
                                .and_then(|m| m.as_str())
                                .or_else(|| e.as_str())
                        })
                        .unwrap_or("generation failed");
                    let tail = log_buf.lock().await.join(" | ");
                    return Err(AppError::EngineStartFailed(format!(
                        "sd-server job {other}: {msg} ({tail})"
                    )));
                }
            }
        }
    }

    /// Requests a non-destructive sub-second interrupt via `POST /sdapi/v1/interrupt` so
    /// `sd-server` aborts sampling after the current diffusion step while keeping all weights
    /// hot in VRAM. Returns `true` if the server unwound the request cleanly within 4s.
    async fn try_interrupt_in_flight<F>(&self, port: u16, req_fut: &mut std::pin::Pin<&mut F>) -> bool
    where
        F: std::future::Future<Output = Result<reqwest::Response, reqwest::Error>>,
    {
        let interrupt_url = format!("http://127.0.0.1:{port}/sdapi/v1/interrupt");
        let cancel_start = Instant::now();
        let post_ok = self
            .client
            .post(&interrupt_url)
            .timeout(Duration::from_millis(1200))
            .send()
            .await
            .is_ok_and(|r| r.status().is_success());
        if !post_ok {
            return false;
        }
        match tokio::time::timeout(Duration::from_secs(4), req_fut.as_mut()).await {
            Ok(_) => {
                let still_alive = self
                    .inner
                    .lock()
                    .await
                    .as_mut()
                    .is_some_and(|srv| matches!(srv.child.try_wait(), Ok(None)));
                tracing::info!(
                    cancel_ms = cancel_start.elapsed().as_millis() as u64,
                    still_alive,
                    "sd-server non-destructive interrupt completed"
                );
                still_alive
            }
            Err(_) => {
                tracing::warn!("sd-server interrupt timed out after 4s; falling back to unload");
                false
            }
        }
    }
}
