use std::sync::Arc;

use openloka_core::AppError;

use crate::engine::controller::RuntimeController;
use crate::engine::lifecycle::resolve_auto_overrides_with_hw_fp;
use crate::events::EventSink;
use crate::fabric::compute_hardware_fingerprint;
use crate::hardware::create_hardware_probe;
use crate::store::Store;

impl RuntimeController {
    /// Ensures a model is running, serializing concurrent wake requests via `start_mutex`.
    pub async fn ensure_model_running(
        &self,
        store: &Store,
        requested_model: Option<&str>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        if let Some(url) = self.active_internal_base_url().await {
            return Ok(url);
        }

        let _wake_guard = self.lock_start_mutex().await;
        if let Some(url) = self.active_internal_base_url().await {
            return Ok(url);
        }

        let models = store.list_models()?;
        if models.is_empty() {
            return Err(AppError::ModelNotLoaded(
                "No models indexed in OpenLoka for auto-wake".to_string(),
            ));
        }

        let last_id = self.last_launched_model_id().await;
        let target = requested_model
            .and_then(|req| {
                models
                    .iter()
                    .find(|m| m.display_name.eq_ignore_ascii_case(req) || m.id == req)
            })
            .or_else(|| {
                last_id
                    .as_deref()
                    .and_then(|id| models.iter().find(|m| id == m.id))
            })
            .or_else(|| models.first())
            .cloned()
            .ok_or_else(|| AppError::ModelNotLoaded("No model available".to_string()))?;

        let engine = store.get_active_engine()?.ok_or_else(|| {
            AppError::EngineNotFound("No active inference engine installed".to_string())
        })?;
        let overrides = self.last_overrides().await;
        let hw = create_hardware_probe().snapshot().await?;

        self.start_model(&target, &engine, &hw, overrides.as_ref(), sink)
            .await?;
        let _ = store.touch_model_used(&target.id);

        self.active_internal_base_url().await.ok_or_else(|| {
            AppError::ModelNotLoaded("Engine started but internal URL unavailable".to_string())
        })
    }

    /// Ensures a specific model ID is running, performing a clean Hot-Swap Handoff
    /// if a different model is active and no request is currently in flight.
    pub async fn ensure_target_model_running(
        &self,
        store: &Store,
        target_model_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        if self.is_running().await
            && self.active_model_id().await.as_deref() == Some(target_model_id)
        {
            if let Some(url) = self.active_internal_base_url().await {
                return Ok(url);
            }
        }

        let _wake_guard = self.lock_start_mutex().await;
        if self.is_running().await
            && self.active_model_id().await.as_deref() == Some(target_model_id)
        {
            if let Some(url) = self.active_internal_base_url().await {
                return Ok(url);
            }
        }

        if self.is_running().await {
            if self.in_flight_count() > 0 {
                return Err(AppError::RuntimeBusy(
                    "Another model generation is currently in flight; please retry after it finishes.".to_string(),
                ));
            }
            let _ = self.stop_model(Arc::clone(&sink)).await?;
        }

        let target = store.get_model(target_model_id)?;
        let engine = store.get_active_engine()?.ok_or_else(|| {
            AppError::EngineNotFound("No active inference engine installed".to_string())
        })?;
        let hw = create_hardware_probe().snapshot().await?;
        let hw_class =
            openloka_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
        let hw_fp = compute_hardware_fingerprint(&hw);
        let effective_overrides =
            resolve_auto_overrides_with_hw_fp(store, &target, None, Some(hw_class), Some(&hw_fp));
        self.start_model(&target, &engine, &hw, effective_overrides.as_ref(), sink)
            .await?;
        let _ = store.touch_model_used(&target.id);

        self.active_internal_base_url().await.ok_or_else(|| {
            AppError::ModelNotLoaded("Engine started but internal URL unavailable".to_string())
        })
    }
}
