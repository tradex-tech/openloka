import { create } from "zustand";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  NpuAcceleratorStatus,
  RagCitation,
  RagDocumentRecord,
  RagEngineProgressEvent,
  RagEngineStatus,
  RagIndexProgressEvent,
  RagProjectSummary,
  RagWatchedFolderRecord,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";

function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const raw = String(reader.result ?? "");
      const comma = raw.indexOf(",");
      resolve(comma >= 0 ? raw.slice(comma + 1) : raw);
    };
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

export interface NpuInstallProgressEvent {
  phase: string;
  percent: number;
  speedBps?: number;
}

interface ProjectRagState {
  engineStatus: RagEngineStatus | null;
  engineProgress: RagEngineProgressEvent | null;
  installingEngine: boolean;
  npuStatus: NpuAcceleratorStatus | null;
  npuProgress: NpuInstallProgressEvent | null;
  installingNpu: boolean;
  summariesByProject: Record<string, RagProjectSummary>;
  documentsByProject: Record<string, RagDocumentRecord[]>;
  watchedFoldersByProject: Record<string, RagWatchedFolderRecord[]>;
  folderBusyId: string | null;
  indexProgress: RagIndexProgressEvent | null;
  ingesting: boolean;
  drawerOpen: boolean;
  activePreviewCitation: RagCitation | null;
  error: string | null;
  setDrawerOpen: (open: boolean) => void;
  setActivePreviewCitation: (citation: RagCitation | null) => void;
  refreshEngineStatus: () => Promise<void>;
  installEngine: () => Promise<void>;
  installNpuAccelerator: () => Promise<void>;
  toggleNpuAccelerator: (enabled: boolean) => Promise<void>;
  loadProjectRag: (projectId: string) => Promise<void>;
  toggleStrictGrounding: (projectId: string, strict: boolean) => Promise<void>;
  ingestPaths: (projectId: string, paths: string[]) => Promise<void>;
  ingestDroppedFiles: (projectId: string, files: FileList | File[]) => Promise<void>;
  bindWatchedFolder: (projectId: string, folderPath: string) => Promise<void>;
  toggleWatchedFolder: (projectId: string, folderId: string, enabled: boolean) => Promise<void>;
  rescanWatchedFolder: (projectId: string, folderId: string) => Promise<void>;
  removeWatchedFolder: (projectId: string, folderId: string) => Promise<void>;
  deleteDocument: (projectId: string, documentId: string) => Promise<void>;
  clearProject: (projectId: string) => Promise<void>;
  initRagListeners: () => Promise<() => void>;
}

export const useProjectRagStore = create<ProjectRagState>((set, get) => ({
  engineStatus: null,
  engineProgress: null,
  installingEngine: false,
  npuStatus: null,
  npuProgress: null,
  installingNpu: false,
  summariesByProject: {},
  documentsByProject: {},
  watchedFoldersByProject: {},
  folderBusyId: null,
  indexProgress: null,
  ingesting: false,
  drawerOpen: false,
  activePreviewCitation: null,
  error: null,

  setDrawerOpen: (open) => set({ drawerOpen: open, error: null }),
  setActivePreviewCitation: (citation) => set({ activePreviewCitation: citation }),

  refreshEngineStatus: async () => {
    if (!isTauriRuntime()) return;
    try {
      const [status, npu] = await Promise.all([
        tauriClient.getRagEngineStatus(),
        tauriClient.getNpuAcceleratorStatus().catch(() => null),
      ]);
      set({ engineStatus: status, npuStatus: npu });
    } catch {
      // ignore outside Tauri
    }
  },

  installEngine: async () => {
    if (!isTauriRuntime() || get().installingEngine) return;
    set({ installingEngine: true, error: null });
    try {
      const status = await tauriClient.installRagEngine();
      set({
        engineStatus: status,
        installingEngine: false,
        engineProgress: null,
      });
    } catch (err) {
      set({
        installingEngine: false,
        engineProgress: null,
        error: isAppErrorPayload(err) ? err.message : String(err),
      });
    }
  },

  installNpuAccelerator: async () => {
    if (!isTauriRuntime() || get().installingNpu) return;
    set({ installingNpu: true, error: null });
    try {
      const npu = await tauriClient.installNpuAccelerator();
      set({
        npuStatus: npu,
        installingNpu: false,
        npuProgress: null,
      });
    } catch (err) {
      set({
        installingNpu: false,
        npuProgress: null,
        error: isAppErrorPayload(err) ? err.message : String(err),
      });
    }
  },

  toggleNpuAccelerator: async (enabled) => {
    if (!isTauriRuntime()) {
      set((s) =>
        s.npuStatus
          ? {
              npuStatus: {
                ...s.npuStatus,
                enabled,
                activeLane:
                  enabled && s.npuStatus.runtimeInstalled && s.npuStatus.fp16ModelsInstalled
                    ? "intel_npu_openvino"
                    : "cpu_pcore",
              },
            }
          : s,
      );
      return;
    }
    try {
      const npu = await tauriClient.setNpuAcceleratorEnabled(enabled);
      set({ npuStatus: npu });
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    }
  },

  loadProjectRag: async (projectId) => {
    if (!isTauriRuntime() || !projectId) return;
    try {
      const [summary, docs, folders, engine, npu] = await Promise.all([
        tauriClient.getRagProjectSummary(projectId),
        tauriClient.listRagDocuments(projectId),
        tauriClient.listRagWatchedFolders(projectId).catch(() => [] as RagWatchedFolderRecord[]),
        tauriClient.getRagEngineStatus(),
        tauriClient.getNpuAcceleratorStatus().catch(() => null),
      ]);
      set((s) => ({
        engineStatus: engine,
        npuStatus: npu ?? s.npuStatus,
        summariesByProject: { ...s.summariesByProject, [projectId]: summary },
        documentsByProject: { ...s.documentsByProject, [projectId]: docs },
        watchedFoldersByProject: { ...s.watchedFoldersByProject, [projectId]: folders },
      }));
    } catch {
      // ignore outside Tauri
    }
  },

  toggleStrictGrounding: async (projectId, strict) => {
    if (!isTauriRuntime()) {
      set((s) => {
        const cur = s.summariesByProject[projectId];
        if (!cur) return s;
        return {
          summariesByProject: {
            ...s.summariesByProject,
            [projectId]: { ...cur, strictGrounding: strict },
          },
        };
      });
      return;
    }
    try {
      const summary = await tauriClient.setProjectStrictGrounding(projectId, strict);
      set((s) => ({
        summariesByProject: { ...s.summariesByProject, [projectId]: summary },
      }));
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    }
  },

  ingestPaths: async (projectId, paths) => {
    if (!isTauriRuntime() || paths.length === 0 || get().ingesting) return;
    set({ ingesting: true, error: null });
    try {
      const docs = await tauriClient.ingestRagPaths(projectId, paths);
      const [summary, engine] = await Promise.all([
        tauriClient.getRagProjectSummary(projectId),
        tauriClient.getRagEngineStatus(),
      ]);
      set((s) => ({
        ingesting: false,
        indexProgress: null,
        engineStatus: engine,
        documentsByProject: { ...s.documentsByProject, [projectId]: docs },
        summariesByProject: { ...s.summariesByProject, [projectId]: summary },
      }));
    } catch (err) {
      set({
        ingesting: false,
        indexProgress: null,
        error: isAppErrorPayload(err) ? err.message : String(err),
      });
    }
  },

  ingestDroppedFiles: async (projectId, files) => {
    const list = Array.from(files).filter((f) => !f.type.startsWith("image/"));
    if (!isTauriRuntime() || list.length === 0 || get().ingesting) return;
    set({ ingesting: true, error: null });
    try {
      let latestDocs: RagDocumentRecord[] | null = null;
      for (const file of list) {
        const b64 = await fileToBase64(file);
        latestDocs = await tauriClient.ingestRagBytes(projectId, file.name, b64);
      }
      const [summary, engine] = await Promise.all([
        tauriClient.getRagProjectSummary(projectId),
        tauriClient.getRagEngineStatus(),
      ]);
      set((s) => ({
        ingesting: false,
        indexProgress: null,
        engineStatus: engine,
        documentsByProject: latestDocs
          ? { ...s.documentsByProject, [projectId]: latestDocs }
          : s.documentsByProject,
        summariesByProject: { ...s.summariesByProject, [projectId]: summary },
      }));
    } catch (err) {
      set({
        ingesting: false,
        indexProgress: null,
        error: isAppErrorPayload(err) ? err.message : String(err),
      });
    }
  },

  bindWatchedFolder: async (projectId, folderPath) => {
    if (!isTauriRuntime() || !folderPath.trim()) return;
    set({ folderBusyId: "binding", error: null });
    try {
      await tauriClient.addRagWatchedFolder(projectId, folderPath, true);
      await get().loadProjectRag(projectId);
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    } finally {
      set({ folderBusyId: null });
    }
  },

  toggleWatchedFolder: async (projectId, folderId, enabled) => {
    if (!isTauriRuntime()) return;
    set({ folderBusyId: folderId, error: null });
    try {
      await tauriClient.setRagWatchedFolderEnabled(folderId, enabled);
      await get().loadProjectRag(projectId);
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    } finally {
      set({ folderBusyId: null });
    }
  },

  rescanWatchedFolder: async (projectId, folderId) => {
    if (!isTauriRuntime()) return;
    set({ folderBusyId: folderId, error: null });
    try {
      await tauriClient.rescanRagWatchedFolder(folderId);
      await get().loadProjectRag(projectId);
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    } finally {
      set({ folderBusyId: null });
    }
  },

  removeWatchedFolder: async (projectId, folderId) => {
    if (!isTauriRuntime()) return;
    set({ folderBusyId: folderId, error: null });
    try {
      await tauriClient.removeRagWatchedFolder(folderId, true);
      await get().loadProjectRag(projectId);
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    } finally {
      set({ folderBusyId: null });
    }
  },

  deleteDocument: async (projectId, documentId) => {
    if (!isTauriRuntime()) return;
    try {
      const docs = await tauriClient.deleteRagDocument(projectId, documentId);
      const summary = await tauriClient.getRagProjectSummary(projectId);
      set((s) => ({
        documentsByProject: { ...s.documentsByProject, [projectId]: docs },
        summariesByProject: { ...s.summariesByProject, [projectId]: summary },
      }));
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    }
  },

  clearProject: async (projectId) => {
    if (!isTauriRuntime()) return;
    try {
      const summary = await tauriClient.clearProjectRag(projectId);
      set((s) => ({
        documentsByProject: { ...s.documentsByProject, [projectId]: [] },
        watchedFoldersByProject: { ...s.watchedFoldersByProject, [projectId]: [] },
        summariesByProject: { ...s.summariesByProject, [projectId]: summary },
      }));
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.message : String(err) });
    }
  },

  initRagListeners: async () => {
    if (!isTauriRuntime()) return () => {};
    const unEngine = await tauriClient.listen<RagEngineProgressEvent>(
      "rag://engine-progress",
      (evt) => {
        set({ engineProgress: evt.phase === "ready" ? null : evt });
      },
    );
    const unIndex = await tauriClient.listen<RagIndexProgressEvent>(
      "rag://index-progress",
      (evt) => {
        set({ indexProgress: evt.phase === "done" ? null : evt });
      },
    );
    const unFolders = await tauriClient.listen<{
      projectId: string;
      folders: RagWatchedFolderRecord[];
    }>("rag://watched-folders-updated", (evt) => {
      set((s) => ({
        watchedFoldersByProject: {
          ...s.watchedFoldersByProject,
          [evt.projectId]: evt.folders,
        },
      }));
    });
    const unDocs = await tauriClient.listen<{ projectId: string }>(
      "rag://documents-updated",
      (evt) => {
        void get().loadProjectRag(evt.projectId);
      },
    );
    const unNpu = await tauriClient.listen<NpuInstallProgressEvent>(
      "npu://install-progress",
      (evt) => {
        set({ npuProgress: evt.phase === "done" ? null : evt });
      },
    );
    return () => {
      unEngine();
      unIndex();
      unFolders();
      unDocs();
      unNpu();
    };
  },
}));
