import type {
  KbManifest,
  MirrorId,
  RagDocumentRecord,
  RagEngineStatus,
  RagProjectSummary,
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
