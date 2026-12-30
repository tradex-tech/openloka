mod bootstrap;
mod commands;
mod event_sink;

use std::sync::{Arc, Mutex};

use openloka_core::BrandManifest;
use openloka_runtime::engine::ioring_moe::set_ioring_moe_enabled;
use openloka_runtime::engine::manager::EngineManager;
use openloka_runtime::fabric::npu_openvino::set_npu_accelerator_enabled;
use openloka_runtime::hub::downloader::DownloadManager;
use openloka_runtime::store::resolve_db_path;
use openloka_runtime::{
    init_logging, ActiveProcessSlot, AppPaths, ArenaService, ChatService, FolderWatchService,
    GatewayServer, KnowledgeSourceRegistry, LocalStoreKnowledgeSource, McpManager, PolicyEngine,
    RagService, ResourceGovernor, RuntimeController, RuntimeExtensions, Store, StudioService,
};
use tauri::{Manager, RunEvent, WindowEvent};
use tracing::info;

use crate::bootstrap::{run_app_setup, SetupServices};

struct LogGuardState(#[allow(dead_code)] Mutex<Option<Box<dyn std::any::Any + Send>>>);

pub struct AppState {
    pub brand: BrandManifest,
    pub policy: PolicyEngine,
    pub kb_registry: Arc<KnowledgeSourceRegistry>,
    pub store: Store,
    pub engine_manager: EngineManager,
    pub downloader: DownloadManager,
    pub runtime: RuntimeController,
    pub gateway: GatewayServer,
    pub chat: ChatService,
    pub arena: ArenaService,
    pub studio: StudioService,
    pub rag: RagService,
    pub folder_watch: FolderWatchService,
    pub mcp: Arc<McpManager>,
    pub governor: ResourceGovernor,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_context_and_extensions(
        tauri::generate_context!(),
        RuntimeExtensions::from_env_or_community(),
    );
}

/// Primary extensible Tauri entrypoint accepting the caller binary crate's `tauri::Context`
/// alongside pluggable `RuntimeExtensions`.
pub fn run_with_context_and_extensions(
    tauri_context: tauri::Context<tauri::Wry>,
    extensions: RuntimeExtensions,
) {
    let brand = extensions.brand.normalized();
    AppPaths::init_from_brand(&brand);
    openloka_runtime::store::migrate_legacy_openloom_data_on_startup();
    let log_guard: Option<Box<dyn std::any::Any + Send>> = match init_logging() {
        Ok((dir, guard)) => {
            info!(
                brand_id = %brand.brand_id,
                product = %brand.product_name,
                log_dir = %dir.display(),
                version = env!("CARGO_PKG_VERSION"),
                "Desktop runtime started"
            );
            Some(Box::new(guard))
        }
        Err(err) => {
            eprintln!("Failed to initialize rolling logger: {err}");
            None
        }
    };

    let db_path = resolve_db_path();
    let store = Store::open(&db_path).expect("failed to initialize SQLite store");

    // Restore persisted v0.7 NPU & IoRing toggle preferences.
    let npu_pref = store
        .get_setting("npu_accelerator_enabled")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    set_npu_accelerator_enabled(npu_pref);
    let ioring_pref = store
        .get_setting("ioring_moe_enabled")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    set_ioring_moe_enabled(ioring_pref);

    let policy = PolicyEngine::new(
        brand.clone(),
        extensions.license_provider,
        extensions.policy_source,
        extensions.audit_sink,
    );
    let boot_policy = policy.sync_process_network_gate(Some(&store));
    let kb_registry = Arc::new(KnowledgeSourceRegistry::new(
        Arc::new(LocalStoreKnowledgeSource::new(store.clone())),
        extensions.extra_knowledge_sources,
    ));
    openloka_runtime::provision_preloaded_seed_assets(&store, &kb_registry);
    let engine_manager = EngineManager::new();
    if let Ok(disk_engines) = engine_manager.list_engines() {
        for rec in &disk_engines {
            let _ = store.upsert_engine(rec);
        }
    }

    let active_process = ActiveProcessSlot::new();
    let exit_slot = active_process.clone();
    let governor = ResourceGovernor::new();
    let rag = RagService::new(governor.clone())
        .with_extensions(policy.clone(), Arc::clone(&kb_registry));
    let folder_watch = FolderWatchService::new(store.clone(), rag.clone());
    let runtime = RuntimeController::new(active_process)
        .with_governor(governor.clone())
        .with_policy(policy.clone());
    let gateway = GatewayServer::new(store.clone(), runtime.clone())
        .with_rag(rag.clone())
        .with_policy(policy.clone());
    let chat = ChatService::new();
    let arena = ArenaService::new();
    let studio = StudioService::new();
    let mcp = Arc::new(McpManager::new().with_policy(policy.clone()));
    let mcp_exit = Arc::clone(&mcp);
    let downloader = DownloadManager::new();

    let setup_services = SetupServices {
        brand: brand.clone(),
        store: store.clone(),
        downloader: downloader.clone(),
        studio: studio.clone(),
        runtime: runtime.clone(),
        governor: governor.clone(),
        gateway: gateway.clone(),
        folder_watch: folder_watch.clone(),
        boot_gateway_policy: boot_policy.gateway_policy,
    };
    let studio_exit = studio.clone();
    let store_close = store.clone();

    let app_state = AppState {
        brand,
        policy,
        kb_registry,
        store,
        engine_manager,
        downloader,
        runtime,
        gateway,
        chat,
        arena,
        studio,
        rag,
        folder_watch,
        mcp,
        governor,
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(LogGuardState(Mutex::new(log_guard)))
        .manage(app_state)
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let minimize_to_tray = store_close
                    .get_setting("minimize_to_tray")
                    .ok()
                    .flatten()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(move |app| run_app_setup(app, setup_services))
        .invoke_handler(tauri::generate_handler![
            // Hardware & v0.7 Deep Accelerators
            commands::hardware::get_hardware_snapshot,
            commands::hardware::get_hardware_budget,
            commands::hardware::refresh_memory,
            commands::hardware::get_top_memory_processes,
            commands::hardware::inspect_gguf_and_plan,
            commands::hardware::get_hardware_calibration,
            commands::hardware::run_hardware_calibration,
            commands::accelerators::get_npu_accelerator_status,
            commands::accelerators::install_npu_accelerator,
            commands::accelerators::set_npu_accelerator_enabled,
            commands::accelerators::get_ioring_moe_status,
            commands::accelerators::set_ioring_moe_enabled,
            commands::accelerators::benchmark_ioring_moe,
            // Engine
            commands::engine::list_engines,
            commands::engine::fetch_available_engine_releases,
            commands::engine::install_engine,
            commands::engine::import_engine_zip,
            commands::engine::set_active_engine,
            // Hub
            commands::hub::list_models,
            commands::hub::list_model_directories,
            commands::hub::add_model_directory,
            commands::hub::remove_model_directory,
            commands::hub::delete_model,
            commands::hub::scan_models,
            commands::hub::search_remote_models,
            commands::hub::get_model_rankings,
            commands::hub::preflight_remote_gguf,
            commands::hub::list_downloads,
            commands::hub::start_download,
            commands::hub::pause_download,
            commands::hub::resume_download,
            commands::hub::cancel_download,
            commands::hub::remove_download,
            commands::hub::get_security_settings,
            commands::hub::set_security_settings,
            commands::hub::set_model_force_safe_template,
            // Runtime
            commands::runtime::compute_launch_plan,
            commands::runtime::start_model,
            commands::runtime::stop_model,
            commands::runtime::get_runtime_status,
            commands::runtime::get_compute_lanes_snapshot,
            commands::runtime::get_engine_logs,
            commands::runtime::run_quick_benchmark,
            commands::runtime::list_compatible_drafters,
            commands::runtime::get_dual_brain_config,
            commands::runtime::set_dual_brain_config,
            // Chat
            commands::chat::list_projects,
            commands::chat::create_project,
            commands::chat::update_project,
            commands::chat::delete_project,
            commands::chat::move_conversation_to_project,
            commands::chat::list_conversations,
            commands::chat::create_conversation,
            commands::chat::update_conversation,
            commands::chat::get_messages,
            commands::chat::delete_conversation,
            commands::chat::delete_message,
            commands::chat::send_chat_message,
            commands::chat::chat_prewarm_images,
            commands::chat::regenerate_last_message,
            commands::chat::abort_generation,
            commands::chat::get_model_profile,
            // Gateway
            commands::gateway::get_gateway_status,
            commands::gateway::update_gateway_config,
            // Settings & Commercial Governance Context
            commands::settings::get_runtime_context,
            commands::settings::activate_license,
            commands::settings::export_compliance_audit_bundle,
            commands::settings::get_all_settings,
            commands::settings::set_setting,
            commands::settings::open_logs_dir,
            // Studio
            commands::studio::studio_list_collections,
            commands::studio::studio_create_collection,
            commands::studio::studio_rename_collection,
            commands::studio::studio_delete_collection,
            commands::studio::studio_list_assets,
            commands::studio::studio_get_lineage,
            commands::studio::studio_move_asset,
            commands::studio::studio_update_asset_meta,
            commands::studio::studio_delete_asset,
            commands::studio::studio_import_image,
            commands::studio::studio_import_image_bytes,
            commands::studio::studio_reveal_in_explorer,
            commands::studio::studio_export_asset,
            commands::studio::studio_quick_edit,
            commands::studio::studio_remove_background,
            commands::studio::studio_erase_object,
            commands::studio::studio_upscale_image,
            commands::studio::studio_start_batch,
            commands::studio::studio_cancel_job,
            commands::studio::studio_install_tool_runtime,
            commands::studio::studio_list_models,
            commands::studio::studio_get_catalog,
            commands::studio::studio_list_accelerator_packs,
            commands::studio::studio_install_accelerator_pack,
            commands::studio::studio_remove_accelerator_pack,
            commands::studio::studio_scan_local_models,
            commands::studio::studio_delete_model,
            commands::studio::studio_get_engine_status,
            commands::studio::studio_list_engine_statuses,
            commands::studio::studio_install_sdcpp_engine,
            commands::studio::studio_import_sdcpp_zip,
            commands::studio::studio_download_catalog_model,
            commands::studio::studio_list_downloads,
            commands::studio::studio_pause_download,
            commands::studio::studio_resume_download,
            commands::studio::studio_remove_download,
            commands::studio::studio_search_remote_models,
            commands::studio::studio_download_remote_model,
            commands::studio::studio_enhance_prompt,
            commands::studio::studio_generate_image,
            commands::studio::studio_edit_image,
            commands::studio::studio_list_sessions,
            commands::studio::studio_create_session,
            commands::studio::studio_delete_session,
            commands::studio::studio_list_session_assets,
            commands::studio::studio_get_runtime_status,
            commands::studio::studio_unload_runtime,
            commands::studio::studio_list_id_photo_presets,
            commands::studio::studio_generate_id_photo,
            commands::studio::studio_export_id_photo_sheet,
            commands::studio::studio_run_ocr,
            commands::studio::studio_restore_faces,
            commands::studio::studio_generate_video,
            commands::studio::studio_extract_video_frame,
            // MCP
            commands::mcp::mcp_list_servers,
            commands::mcp::mcp_upsert_server,
            commands::mcp::mcp_delete_server,
            commands::mcp::mcp_connect_server,
            commands::mcp::mcp_disconnect_server,
            commands::mcp::mcp_list_statuses,
            commands::mcp::mcp_list_tools,
            commands::mcp::mcp_resolve_tool_approval,
            // Arena
            commands::arena::arena_get_presets,
            commands::arena::arena_start_run,
            commands::arena::arena_cancel_run,
            commands::arena::arena_list_runs,
            commands::arena::arena_set_winner,
            commands::arena::arena_delete_run,
            commands::arena::arena_build_scorecard,
            // LLM Speculative Accelerator Packs & Empirical Speedup Gate
            commands::runtime::llm_list_accelerator_packs,
            commands::runtime::llm_install_accelerator_pack,
            commands::runtime::llm_remove_accelerator_pack,
            commands::runtime::llm_list_speculative_verdicts,
            commands::runtime::llm_verify_speculative_speedup,
            // Project Knowledge Base (3-Tier Commercial Offline RAG + v0.7 Live Folder Watch)
            commands::rag::rag_get_engine_status,
            commands::rag::rag_install_engine,
            commands::rag::rag_get_project_summary,
            commands::rag::rag_set_strict_grounding,
            commands::rag::rag_list_documents,
            commands::rag::rag_ingest_paths,
            commands::rag::rag_ingest_bytes,
            commands::rag::rag_delete_document,
            commands::rag::rag_clear_project,
            commands::rag::rag_list_watched_folders,
            commands::rag::rag_add_watched_folder,
            commands::rag::rag_set_watched_folder_enabled,
            commands::rag::rag_rescan_watched_folder,
            commands::rag::rag_remove_watched_folder,
            commands::rag::rag_export_loka_kb,
        ])
        .build(tauri_context)
        .expect("error while building desktop application");

    app.run(move |_app_handle, event| {
        if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
            tauri::async_runtime::block_on(mcp_exit.disconnect_all());
            studio_exit.sd_server().kill_sync();
            exit_slot.kill_blocking();
        }
    });
}
