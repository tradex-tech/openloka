import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BackendKind,
  FaceRestoreRequest,
  IdPhotoPresetSpec,
  IdPhotoRequest,
  MirrorId,
  OcrResult,
  QuickEditOps,
  StudioAcceleratorPack,
  StudioAsset,
  StudioAssetsUpdatedEvent,
  StudioCatalogItem,
  StudioCollection,
  StudioDownloadTask,
  StudioEditRequest,
  StudioEngineStatus,
  StudioGenerateRequest,
  StudioGenerateVideoRequest,
  StudioJobDoneEvent,
  StudioJobErrorEvent,
  StudioJobPreviewEvent,
  StudioJobProgressEvent,
  StudioMediaType,
  StudioModelRecord,
  StudioModelRole,
  StudioPromptMode,
  StudioRemoteModelResult,
  StudioRuntimeStatus,
  StudioSession,
  UpscalePreset,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

function safeListen<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    return Promise.resolve(() => {});
  }
  return listen<T>(event, (e) => handler(e.payload));
}

export const studioClient = {
  studioListCollections(): Promise<StudioCollection[]> {
    return callIpc<StudioCollection[]>("studio_list_collections");
  },
  studioCreateCollection(name: string): Promise<StudioCollection> {
    return callIpc<StudioCollection>("studio_create_collection", { name });
  },
  studioRenameCollection(collectionId: string, name: string): Promise<StudioCollection> {
    return callIpc<StudioCollection>("studio_rename_collection", { collectionId, name });
  },
  studioDeleteCollection(collectionId: string, moveToInbox = true): Promise<void> {
    return callIpc<void>("studio_delete_collection", { collectionId, moveToInbox });
  },
  studioListAssets(params?: {
    collectionId?: string | null;
    inboxOnly?: boolean;
    mediaType?: StudioMediaType | null;
    favoriteOnly?: boolean;
    query?: string;
    tag?: string | null;
  }): Promise<StudioAsset[]> {
    return callIpc<StudioAsset[]>("studio_list_assets", {
      collectionId: params?.collectionId ?? null,
      inboxOnly: params?.inboxOnly ?? false,
      mediaType: params?.mediaType ?? null,
      favoriteOnly: params?.favoriteOnly ?? false,
      query: params?.query ?? null,
      tag: params?.tag ?? null,
    });
  },
  studioGetLineage(rootAssetId: string): Promise<StudioAsset[]> {
    return callIpc<StudioAsset[]>("studio_get_lineage", { rootAssetId });
  },
  studioMoveAsset(assetId: string, collectionId: string | null): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_move_asset", { assetId, collectionId });
  },
  studioUpdateAssetMeta(params: {
    assetId: string;
    isFavorite?: boolean;
    tags?: string[];
  }): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_update_asset_meta", {
      assetId: params.assetId,
      isFavorite: params.isFavorite ?? null,
      tags: params.tags ?? null,
    });
  },
  studioDeleteAsset(assetId: string, deleteFile = true): Promise<void> {
    return callIpc<void>("studio_delete_asset", { assetId, deleteFile });
  },
  studioImportImage(sourcePath: string, collectionId?: string | null): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_import_image", {
      sourcePath,
      collectionId: collectionId ?? null,
    });
  },
  studioImportImageBytes(params: {
    bytesBase64: string;
    mimeType?: string;
    collectionId?: string | null;
  }): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_import_image_bytes", {
      bytesBase64: params.bytesBase64,
      mimeType: params.mimeType ?? null,
      collectionId: params.collectionId ?? null,
    });
  },
  studioRevealInExplorer(params: {
    assetId?: string;
    collectionId?: string;
  }): Promise<void> {
    return callIpc<void>("studio_reveal_in_explorer", {
      assetId: params.assetId ?? null,
      collectionId: params.collectionId ?? null,
    });
  },
  studioExportAsset(params: {
    assetId: string;
    targetPath: string;
    format?: "png" | "jpg" | "webp";
    quality?: number;
  }): Promise<void> {
    return callIpc<void>("studio_export_asset", {
      assetId: params.assetId,
      targetPath: params.targetPath,
      format: params.format ?? null,
      quality: params.quality ?? null,
    });
  },
  studioQuickEdit(assetId: string, ops: QuickEditOps): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_quick_edit", { assetId, ops });
  },
  studioRemoveBackground(assetId: string): Promise<string> {
    return callIpc<string>("studio_remove_background", { assetId });
  },
  studioEraseObject(
    assetId: string,
    maskBase64: string,
    featherPx?: number,
  ): Promise<string> {
    return callIpc<string>("studio_erase_object", {
      assetId,
      maskBase64,
      featherPx: featherPx ?? null,
    });
  },
  studioUpscaleImage(
    assetId: string,
    scale: 2 | 4,
    preset: UpscalePreset,
  ): Promise<string> {
    return callIpc<string>("studio_upscale_image", { assetId, scale, preset });
  },
  studioStartBatch(params: {
    paths: string[];
    tool: "bg_remove" | "upscale";
    outputDir: string;
    scale?: 2 | 4;
    preset?: UpscalePreset;
  }): Promise<string> {
    return callIpc<string>("studio_start_batch", {
      paths: params.paths,
      tool: params.tool,
      outputDir: params.outputDir,
      scale: params.scale ?? 2,
      preset: params.preset ?? "photo",
    });
  },
  studioCancelJob(jobId: string): Promise<boolean> {
    return callIpc<boolean>("studio_cancel_job", { jobId });
  },
  studioInstallToolRuntime(engineKind: "onnx" | "realesrgan"): Promise<string> {
    return callIpc<string>("studio_install_tool_runtime", { engineKind });
  },
  studioListModels(role?: StudioModelRole | null): Promise<StudioModelRecord[]> {
    return callIpc<StudioModelRecord[]>("studio_list_models", { role: role ?? null });
  },
  studioGetCatalog(): Promise<StudioCatalogItem[]> {
    return callIpc<StudioCatalogItem[]>("studio_get_catalog");
  },
  studioScanLocalModels(directoryPath: string): Promise<StudioModelRecord[]> {
    return callIpc<StudioModelRecord[]>("studio_scan_local_models", { directoryPath });
  },
  studioDeleteModel(modelId: string): Promise<void> {
    return callIpc<void>("studio_delete_model", { modelId });
  },
  studioGetEngineStatus(): Promise<StudioEngineStatus> {
    return callIpc<StudioEngineStatus>("studio_get_engine_status");
  },
  studioListEngineStatuses(): Promise<StudioEngineStatus[]> {
    return callIpc<StudioEngineStatus[]>("studio_list_engine_statuses");
  },
  studioInstallSdcppEngine(backend: BackendKind): Promise<StudioEngineStatus> {
    return callIpc<StudioEngineStatus>("studio_install_sdcpp_engine", { backend });
  },
  studioImportSdcppZip(zipPath: string, backend: BackendKind): Promise<StudioEngineStatus> {
    return callIpc<StudioEngineStatus>("studio_import_sdcpp_zip", { zipPath, backend });
  },
  studioDownloadCatalogModel(catalogId: string, mirror: MirrorId): Promise<string> {
    return callIpc<string>("studio_download_catalog_model", { catalogId, mirror });
  },
  studioListDownloads(): Promise<StudioDownloadTask[]> {
    return callIpc<StudioDownloadTask[]>("studio_list_downloads");
  },
  studioPauseDownload(jobId: string): Promise<boolean> {
    return callIpc<boolean>("studio_pause_download", { jobId });
  },
  studioResumeDownload(jobId: string): Promise<void> {
    return callIpc<void>("studio_resume_download", { jobId });
  },
  studioRemoveDownload(jobId: string): Promise<void> {
    return callIpc<void>("studio_remove_download", { jobId });
  },
  studioSearchRemoteModels(params: {
    query: string;
    mirror: MirrorId;
    limit?: number;
    fitFilter?: import("@/core/types/ipc").RemoteFitFilter;
    sortBy?: import("@/core/types/ipc").RemoteSortBy;
  }): Promise<StudioRemoteModelResult[]> {
    return callIpc<StudioRemoteModelResult[]>("studio_search_remote_models", {
      query: params.query,
      mirror: params.mirror,
      limit: params.limit ?? 12,
      fitFilter: params.fitFilter ?? "runnable",
      sortBy: params.sortBy ?? "best_fit",
    });
  },
  studioDownloadRemoteModel(params: {
    repoId: string;
    filename: string;
    mirror: MirrorId;
  }): Promise<string> {
    return callIpc<string>("studio_download_remote_model", {
      repoId: params.repoId,
      filename: params.filename,
      mirror: params.mirror,
    });
  },
  studioEnhancePrompt(params: {
    rawPrompt: string;
    mode: StudioPromptMode;
    targetFamily?: string | null;
  }): Promise<string> {
    return callIpc<string>("studio_enhance_prompt", {
      rawPrompt: params.rawPrompt,
      mode: params.mode,
      targetFamily: params.targetFamily ?? null,
    });
  },
  studioGenerateImage(req: StudioGenerateRequest): Promise<string> {
    return callIpc<string>("studio_generate_image", { req });
  },
  studioEditImage(req: StudioEditRequest): Promise<string> {
    return callIpc<string>("studio_edit_image", { req });
  },
  studioListSessions(): Promise<StudioSession[]> {
    return callIpc<StudioSession[]>("studio_list_sessions");
  },
  studioCreateSession(title: string): Promise<StudioSession> {
    return callIpc<StudioSession>("studio_create_session", { title });
  },
  studioDeleteSession(sessionId: string): Promise<void> {
    return callIpc<void>("studio_delete_session", { sessionId });
  },
  studioListSessionAssets(sessionId: string): Promise<StudioAsset[]> {
    return callIpc<StudioAsset[]>("studio_list_session_assets", { sessionId });
  },
  studioGetRuntimeStatus(): Promise<StudioRuntimeStatus> {
    return callIpc<StudioRuntimeStatus>("studio_get_runtime_status");
  },
  studioUnloadRuntime(): Promise<void> {
    return callIpc<void>("studio_unload_runtime");
  },
  studioListIdPhotoPresets(): Promise<IdPhotoPresetSpec[]> {
    return callIpc<IdPhotoPresetSpec[]>("studio_list_id_photo_presets");
  },
  studioGenerateIdPhoto(assetId: string, request: IdPhotoRequest): Promise<string> {
    return callIpc<string>("studio_generate_id_photo", { assetId, request });
  },
  studioExportIdPhotoSheet(assetId: string, request: IdPhotoRequest): Promise<string> {
    return callIpc<string>("studio_export_id_photo_sheet", { assetId, request });
  },
  studioRunOcr(assetId: string): Promise<OcrResult> {
    return callIpc<OcrResult>("studio_run_ocr", { assetId });
  },
  studioRestoreFaces(request: FaceRestoreRequest): Promise<string> {
    return callIpc<string>("studio_restore_faces", { request });
  },
  studioGenerateVideo(req: StudioGenerateVideoRequest): Promise<string> {
    return callIpc<string>("studio_generate_video", { req });
  },
  studioExtractVideoFrame(params: {
    videoAssetId: string;
    pngBase64: string;
    timestampMs: number;
  }): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_extract_video_frame", {
      videoAssetId: params.videoAssetId,
      pngBase64: params.pngBase64,
      timestampMs: params.timestampMs,
    });
  },
  studioListAcceleratorPacks(): Promise<StudioAcceleratorPack[]> {
    return callIpc<StudioAcceleratorPack[]>("studio_list_accelerator_packs");
  },
  studioInstallAcceleratorPack(packId: string, mirror?: MirrorId | null): Promise<string> {
    return callIpc<string>("studio_install_accelerator_pack", {
      packId,
      mirror: mirror ?? null,
    });
  },
  studioRemoveAcceleratorPack(packId: string): Promise<void> {
    return callIpc<void>("studio_remove_accelerator_pack", { packId });
  },

  // Studio events
  onStudioJobProgress(handler: (payload: StudioJobProgressEvent) => void): Promise<UnlistenFn> {
    return safeListen<StudioJobProgressEvent>("studio://job-progress", handler);
  },
  onStudioJobDone(handler: (payload: StudioJobDoneEvent) => void): Promise<UnlistenFn> {
    return safeListen<StudioJobDoneEvent>("studio://job-done", handler);
  },
  onStudioJobError(handler: (payload: StudioJobErrorEvent) => void): Promise<UnlistenFn> {
    return safeListen<StudioJobErrorEvent>("studio://job-error", handler);
  },
  onStudioAssetsUpdated(handler: (payload: StudioAssetsUpdatedEvent) => void): Promise<UnlistenFn> {
    return safeListen<StudioAssetsUpdatedEvent>("studio://assets-updated", handler);
  },
  onStudioDownloadProgress(handler: (payload: StudioDownloadTask) => void): Promise<UnlistenFn> {
    return safeListen<StudioDownloadTask>("studio://download-progress", handler);
  },
  onStudioJobPreview(handler: (payload: StudioJobPreviewEvent) => void): Promise<UnlistenFn> {
    return safeListen<StudioJobPreviewEvent>("studio://job-preview", handler);
  },
  onStudioRuntimeStatus(handler: (payload: StudioRuntimeStatus) => void): Promise<UnlistenFn> {
    return safeListen<StudioRuntimeStatus>("studio://runtime-status", handler);
  },
};
