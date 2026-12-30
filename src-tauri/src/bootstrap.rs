use std::sync::Arc;
use std::time::Duration;

use openloka_core::{BrandManifest, GatewayPolicyMode};
use openloka_runtime::hub::downloader::DownloadManager;
use openloka_runtime::{
    EventSink, FolderWatchService, GatewayServer, ResourceGovernor, RuntimeController, Store,
    StudioService, WorkloadKind,
};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, Manager};
use tracing::{error, info};

use crate::event_sink::TauriEventSink;

pub struct SetupServices {
    pub brand: BrandManifest,
    pub store: Store,
    pub downloader: DownloadManager,
    pub studio: StudioService,
    pub runtime: RuntimeController,
    pub governor: ResourceGovernor,
    pub gateway: GatewayServer,
    pub folder_watch: FolderWatchService,
    pub boot_gateway_policy: GatewayPolicyMode,
}

pub fn run_app_setup(app: &mut App, svc: SetupServices) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.set_title(&svc.brand.product_name);
    }

    let show_label = format!("Show {}", svc.brand.product_name);
    let quit_label = format!("Quit {}", svc.brand.product_name);
    let tray_tooltip = format!("{} — Local AI Runtime", svc.brand.product_name);
    let tray_id = format!("{}-tray", svc.brand.brand_id);
    if let (Ok(open_item), Ok(unload_item), Ok(quit_item)) = (
        MenuItemBuilder::with_id("open", &show_label).build(app),
        MenuItemBuilder::with_id("unload", "Unload Model").build(app),
        MenuItemBuilder::with_id("quit", &quit_label).build(app),
    ) {
        if let Ok(menu) = MenuBuilder::new(app)
            .items(&[&open_item, &unload_item, &quit_item])
            .build()
        {
            let gov_menu = svc.governor.clone();
            let mut builder = TrayIconBuilder::with_id(tray_id)
                .menu(&menu)
                .tooltip(&tray_tooltip)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "unload" => {
                        let gov = gov_menu.clone();
                        let sink: Arc<dyn EventSink> = Arc::new(TauriEventSink::new(app.clone()));
                        tauri::async_runtime::spawn(async move {
                            gov.release_all(sink).await;
                        });
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() {
                builder = builder.icon(icon);
            }
            let _ = builder.build(app);
        }
    }

    let sink = Arc::new(TauriEventSink::new(app.handle().clone()));
    let folder_watch_setup = svc.folder_watch.clone();

    let managed_dir = svc.store.get_managed_models_dir().ok();
    if let Some(ref dir) = managed_dir {
        svc.studio.discover_resumable_downloads(dir, &svc.store);
    }
    let (port, api_key, idle_mins) = svc
        .store
        .get_gateway_config()
        .unwrap_or((svc.brand.default_gateway_port, None, 10));
    let auto_load = svc.store.get_gateway_auto_load();
    let studio_gov = svc.studio.clone();
    let runtime_gov = svc.runtime.clone();
    let gov_init = svc.governor.clone();
    let dl_setup = svc.downloader.clone();
    let gateway_setup = svc.gateway.clone();
    let store_setup = svc.store.clone();
    let boot_gateway_policy = svc.boot_gateway_policy;
    let sink_reaper = sink.clone();

    tauri::async_runtime::spawn(async move {
        let sink_watch: Arc<dyn EventSink> = sink.clone();
        folder_watch_setup.spawn_startup_reconciliation(Duration::from_secs(3), sink_watch);
        let rt_evict = runtime_gov.clone();
        gov_init
            .register_evictor(
                WorkloadKind::Llm,
                Arc::new(move |s| {
                    let rt = rt_evict.clone();
                    Box::pin(async move {
                        if rt.is_running().await && rt.in_flight_count() == 0 {
                            rt.try_hibernate_slot().await;
                            let _ = rt.stop_model(s).await;
                        }
                    })
                }),
            )
            .await;
        let rt_idle = runtime_gov.clone();
        gov_init
            .register_idle_check(
                WorkloadKind::Llm,
                Arc::new(move |s| {
                    let rt = rt_idle.clone();
                    Box::pin(async move { rt.maybe_unload_if_idle_current(s).await })
                }),
            )
            .await;

        let st_evict = studio_gov.clone();
        gov_init
            .register_evictor(
                WorkloadKind::StudioDiffusion,
                Arc::new(move |s| {
                    let st = st_evict.clone();
                    Box::pin(async move {
                        st.sd_server().unload(Some(&s)).await;
                    })
                }),
            )
            .await;
        let st_idle = studio_gov.clone();
        gov_init
            .register_idle_check(
                WorkloadKind::StudioDiffusion,
                Arc::new(move |s| {
                    let st = st_idle.clone();
                    Box::pin(async move { st.sd_server().reap_if_idle(Some(&s)).await })
                }),
            )
            .await;

        gov_init
            .register_evictor(
                WorkloadKind::OnnxGpu,
                Arc::new(|_| {
                    Box::pin(async move {
                        openloka_runtime::fabric::evict_gpu_onnx_sessions();
                    })
                }),
            )
            .await;
        gov_init
            .register_evictor(
                WorkloadKind::OnnxAuxCpu,
                Arc::new(|_| {
                    Box::pin(async move {
                        openloka_runtime::fabric::evict_all_onnx_sessions();
                    })
                }),
            )
            .await;
        gov_init
            .register_idle_check(
                WorkloadKind::OnnxAuxCpu,
                Arc::new(|_| {
                    Box::pin(async move {
                        openloka_runtime::fabric::reap_idle_onnx_sessions() > 0
                    })
                }),
            )
            .await;

        gov_init.start_unified_reaper(Duration::from_secs(15), sink_reaper);

        if let Some(dir) = managed_dir {
            dl_setup.discover_resumable_tasks(&dir).await;
        }
        let sink_prewarm = sink.clone();
        if boot_gateway_policy == GatewayPolicyMode::Disabled {
            info!("Local API gateway disabled by organization policy");
        } else {
            match gateway_setup
                .start_with_options(port, api_key, idle_mins, auto_load, sink)
                .await
            {
                Ok(st) => info!(url = %st.base_url, auto_load, "Local API gateway started"),
                Err(err) => error!(error = %err, "Failed starting local API gateway"),
            }
        }

        let startup_prewarm = store_setup
            .get_setting("startup_prewarm_last_model")
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if startup_prewarm && store_setup.list_models().is_ok_and(|m| !m.is_empty()) {
            let rt_warm = runtime_gov.clone();
            let st_warm = store_setup.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let _ = rt_warm.ensure_model_running(&st_warm, None, sink_prewarm).await;
            });
        }
    });
    Ok(())
}
