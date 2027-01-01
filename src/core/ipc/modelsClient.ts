import type {
  DownloadTask,
  LlmAcceleratorPack,
  LlmSpeculativeGateVerdict,
  MirrorId,
  ModelDirectory,
  ModelRecord,
  PreFlightResult,
  RankingsSnapshot,
  RemoteModelResult,
  ScanSummary,
  SecuritySettings,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

export const modelsClient = {
  listModels(): Promise<ModelRecord[]> {
    return callIpc<ModelRecord[]>("list_models");
  },
  listModelDirectories(): Promise<ModelDirectory[]> {
    return callIpc<ModelDirectory[]>("list_model_directories");
  },
  addModelDirectory(path: string): Promise<ModelDirectory> {
    return callIpc<ModelDirectory>("add_model_directory", { path });
  },
  removeModelDirectory(id: string): Promise<void> {
    return callIpc<void>("remove_model_directory", { id });
  },
  deleteModel(modelId: string): Promise<void> {
    return callIpc<void>("delete_model", { modelId });
  },
  scanModels(detectExternal: boolean): Promise<ScanSummary> {
    return callIpc<ScanSummary>("scan_models", { detectExternal });
  },
  searchRemoteModels(params: {
    query: string;
    mirror: MirrorId;
    limit?: number;
    fitFilter?: import("@/core/types/ipc").RemoteFitFilter;
    hideDegraded?: boolean;
    sortBy?: import("@/core/types/ipc").RemoteSortBy;
  }): Promise<RemoteModelResult[]> {
    return callIpc<RemoteModelResult[]>("search_remote_models", {
      ...params,
      fitFilter: params.fitFilter ?? "runnable",
      sortBy: params.sortBy ?? "best_fit",
    });
  },
  getModelRankings(params?: {
    mirror?: MirrorId;
    forceRefresh?: boolean;
  }): Promise<RankingsSnapshot> {
    return callIpc<RankingsSnapshot>("get_model_rankings", {
      mirror: params?.mirror ?? null,
      forceRefresh: params?.forceRefresh ?? false,
    });
  },
  preflightRemoteGguf(params: {
    repoId: string;
    filename: string;
    mirror: MirrorId;
    totalSizeBytes: number;
    shardCount?: number;
  }): Promise<PreFlightResult> {
    return callIpc<PreFlightResult>("preflight_remote_gguf", params);
  },
  listDownloads(): Promise<DownloadTask[]> {
    return callIpc<DownloadTask[]>("list_downloads");
  },
  startDownload(
    repoId: string,
    filename: string,
    mirror: MirrorId,
    expectedSha256?: string | null,
    includeAccelerator = true,
  ): Promise<DownloadTask> {
    return callIpc<DownloadTask>("start_download", {
      repoId,
      filename,
      mirror,
      expectedSha256: expectedSha256 ?? null,
      includeAccelerator,
    });
  },
  getSecuritySettings(): Promise<SecuritySettings> {
    return callIpc<SecuritySettings>("get_security_settings");
  },
  setSecuritySettings(
    blockHighRisk: boolean,
    trustedPublishers: string[],
  ): Promise<SecuritySettings> {
    return callIpc<SecuritySettings>("set_security_settings", {
      blockHighRisk,
      trustedPublishers,
    });
  },
  setModelForceSafeTemplate(modelId: string, force: boolean): Promise<void> {
    return callIpc<void>("set_model_force_safe_template", { modelId, force });
  },
  pauseDownload(taskId: string): Promise<void> {
    return callIpc<void>("pause_download", { taskId });
  },
  resumeDownload(taskId: string): Promise<void> {
    return callIpc<void>("resume_download", { taskId });
  },
  cancelDownload(taskId: string): Promise<void> {
    return callIpc<void>("cancel_download", { taskId });
  },
  removeDownload(taskId: string): Promise<void> {
    return callIpc<void>("remove_download", { taskId });
  },
  llmListAcceleratorPacks(): Promise<LlmAcceleratorPack[]> {
    return callIpc<LlmAcceleratorPack[]>("llm_list_accelerator_packs");
  },
  llmInstallAcceleratorPack(
    packId: string,
    mirror?: MirrorId,
  ): Promise<LlmAcceleratorPack> {
    return callIpc<LlmAcceleratorPack>("llm_install_accelerator_pack", {
      packId,
      mirror: mirror ?? null,
    });
  },
  llmRemoveAcceleratorPack(packId: string): Promise<void> {
    return callIpc<void>("llm_remove_accelerator_pack", { packId });
  },
  llmListSpeculativeVerdicts(): Promise<LlmSpeculativeGateVerdict[]> {
    return callIpc<LlmSpeculativeGateVerdict[]>("llm_list_speculative_verdicts");
  },
  llmVerifySpeculativeSpeedup(
    modelId: string,
    packId: string,
  ): Promise<LlmSpeculativeGateVerdict> {
    return callIpc<LlmSpeculativeGateVerdict>("llm_verify_speculative_speedup", {
      modelId,
      packId,
    });
  },
};
