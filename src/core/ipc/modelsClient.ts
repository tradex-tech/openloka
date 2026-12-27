import type {
  DownloadTask,
  MirrorId,
  ModelDirectory,
  ModelRecord,
  PreFlightResult,
  RankingsSnapshot,
  RemoteModelResult,
  ScanSummary,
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
    onlyFitting?: boolean;
    hideDegraded?: boolean;
  }): Promise<RemoteModelResult[]> {
    return callIpc<RemoteModelResult[]>("search_remote_models", params);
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
  ): Promise<DownloadTask> {
    return callIpc<DownloadTask>("start_download", { repoId, filename, mirror });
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
};
