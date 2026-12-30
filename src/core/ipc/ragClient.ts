import type {
  KbManifest,
  MirrorId,
  RagDocumentRecord,
  RagEngineStatus,
  RagProjectSummary,
  RagWatchedFolderRecord,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

export const ragClient = {
  getRagEngineStatus(): Promise<RagEngineStatus> {
    return callIpc<RagEngineStatus>("rag_get_engine_status");
  },
  installRagEngine(mirror?: MirrorId): Promise<RagEngineStatus> {
    return callIpc<RagEngineStatus>("rag_install_engine", {
      mirror: mirror ?? null,
    });
  },
  getRagProjectSummary(projectId: string): Promise<RagProjectSummary> {
    return callIpc<RagProjectSummary>("rag_get_project_summary", { projectId });
  },
  setProjectStrictGrounding(
    projectId: string,
    strict: boolean,
  ): Promise<RagProjectSummary> {
    return callIpc<RagProjectSummary>("rag_set_strict_grounding", {
      projectId,
      strict,
    });
  },
  listRagDocuments(projectId: string): Promise<RagDocumentRecord[]> {
    return callIpc<RagDocumentRecord[]>("rag_list_documents", { projectId });
  },
  ingestRagPaths(
    projectId: string,
    paths: string[],
  ): Promise<RagDocumentRecord[]> {
    return callIpc<RagDocumentRecord[]>("rag_ingest_paths", {
      projectId,
      paths,
    });
  },
  ingestRagBytes(
    projectId: string,
    fileName: string,
    bytesBase64: string,
  ): Promise<RagDocumentRecord[]> {
    return callIpc<RagDocumentRecord[]>("rag_ingest_bytes", {
      projectId,
      fileName,
      bytesBase64,
    });
  },
  deleteRagDocument(
    projectId: string,
    documentId: string,
  ): Promise<RagDocumentRecord[]> {
    return callIpc<RagDocumentRecord[]>("rag_delete_document", {
      projectId,
      documentId,
    });
  },
  clearProjectRag(projectId: string): Promise<RagProjectSummary> {
    return callIpc<RagProjectSummary>("rag_clear_project", { projectId });
  },
  listRagWatchedFolders(projectId: string): Promise<RagWatchedFolderRecord[]> {
    return callIpc<RagWatchedFolderRecord[]>("rag_list_watched_folders", {
      projectId,
    });
  },
  addRagWatchedFolder(
    projectId: string,
    folderPath: string,
    recursive = true,
  ): Promise<RagWatchedFolderRecord> {
    return callIpc<RagWatchedFolderRecord>("rag_add_watched_folder", {
      projectId,
      folderPath,
      recursive,
    });
  },
  setRagWatchedFolderEnabled(
    folderId: string,
    enabled: boolean,
  ): Promise<RagWatchedFolderRecord> {
    return callIpc<RagWatchedFolderRecord>("rag_set_watched_folder_enabled", {
      folderId,
      enabled,
    });
  },
  rescanRagWatchedFolder(folderId: string): Promise<RagWatchedFolderRecord> {
    return callIpc<RagWatchedFolderRecord>("rag_rescan_watched_folder", {
      folderId,
    });
  },
  removeRagWatchedFolder(
    folderId: string,
    removeIndexedDocs = true,
  ): Promise<void> {
    return callIpc<void>("rag_remove_watched_folder", {
      folderId,
      removeIndexedDocs,
    });
  },
  exportProjectLokaKb(params: {
    projectId: string;
    kbId: string;
    title: string;
    version: string;
    destPath: string;
  }): Promise<KbManifest> {
    return callIpc<KbManifest>("rag_export_loka_kb", params);
  },
};
