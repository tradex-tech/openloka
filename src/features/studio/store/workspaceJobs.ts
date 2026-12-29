import type { StoreApi } from "zustand";
import { tauriClient } from "@/core/ipc/tauriClient";
import { getStudioModelCapability } from "@/features/models/studioCapability";
import { toAppError, type StudioState, type StudioWorkspaceSlice } from "./types";
import { createWorkspaceGenJobActions } from "./workspaceGenJobs";

type WorkspaceJobActionKeys =
  | "runQuickEdit"
  | "runRemoveBackground"
  | "runGenerateIdPhoto"
  | "runExportIdPhotoSheet"
  | "runEraseObject"
  | "runUpscale"
  | "runFaceRestore"
  | "runOcr"
  | "clearOcr"
  | "setOcrHighlightIndex"
  | "setOnOpenImageModelsCallback"
  | "runRetouchPreset"
  | "generateImage"
  | "generateVideo"
  | "extractVideoFrame"
  | "runEditImage"
  | "startBatch"
  | "cancelActiveJob";

export function createWorkspaceJobActions(
  set: StoreApi<StudioState>["setState"],
  get: StoreApi<StudioState>["getState"],
): Pick<StudioWorkspaceSlice, WorkspaceJobActionKeys> {
  return {
    runQuickEdit: async (ops) => {
      const current = get().activeAsset;
      if (!current) return null;
      try {
        const updated = await tauriClient.studioQuickEdit(current.id, ops);
        set({
          compareBeforeAsset: current,
          activeAsset: updated,
          compareEnabled: true,
          activeTool: "none",
        });
        const lin = await tauriClient.studioGetLineage(updated.rootAssetId);
        set({ lineage: lin });
        await Promise.all([
          get().refreshCollections(),
          get().refreshSessions(),
          get().refreshModels(),
          get().refreshAssets(),
          get().refreshCounts(),
        ]);
        return updated;
      } catch (err) {
        set({ lastError: toAppError(err) });
        return null;
      }
    },

    runRemoveBackground: async () => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioRemoveBackground(current.id);
        set({
          activeJob: {
            jobId,
            phase: "preparing",
            percent: 5,
            currentStep: 0,
            totalSteps: 1,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runGenerateIdPhoto: async (request) => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioGenerateIdPhoto(current.id, request);
        set({
          activeJob: {
            jobId,
            phase: "preparing",
            percent: 5,
            currentStep: 0,
            totalSteps: 2,
            startedAtMs: Date.now(),
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runExportIdPhotoSheet: async (request) => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioExportIdPhotoSheet(current.id, request);
        set({
          activeJob: {
            jobId,
            phase: "preparing",
            percent: 5,
            currentStep: 0,
            totalSteps: 2,
            startedAtMs: Date.now(),
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runEraseObject: async (maskBase64) => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({
          lastError: null,
          noticeKey: null,
          lastUsedMaskBase64: maskBase64,
          lastMaskPrompt: "",
          lastEditWasMasked: true,
          savedPromptBeforeAnnotate: null,
        });
        const jobId = await tauriClient.studioEraseObject(
          current.id,
          maskBase64,
          get().featherPx,
        );
        set({
          activeJob: {
            jobId,
            phase: "preparing",
            percent: 5,
            currentStep: 0,
            totalSteps: 1,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runUpscale: async (scale, preset) => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioUpscaleImage(current.id, scale, preset);
        set({
          activeJob: {
            jobId,
            phase: "preparing",
            percent: 5,
            currentStep: 0,
            totalSteps: 1,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runFaceRestore: async (request) => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioRestoreFaces(request);
        set({
          activeJob: {
            jobId,
            phase: "preparing",
            percent: 5,
            currentStep: 0,
            totalSteps: request.upscaleAfter ? 3 : 2,
            startedAtMs: Date.now(),
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runOcr: async () => {
      const current = get().activeAsset;
      if (!current) return;
      try {
        set({ ocrLoading: true, lastError: null, noticeKey: null, ocrHighlightIndex: null });
        const result = await tauriClient.studioRunOcr(current.id);
        set({
          ocrResult: result,
          ocrAssetId: current.id,
          ocrLoading: false,
        });
      } catch (err) {
        set({ ocrLoading: false, lastError: toAppError(err) });
      }
    },

    clearOcr: () => set({ ocrResult: null, ocrAssetId: null, ocrHighlightIndex: null }),
    setOcrHighlightIndex: (idx) => set({ ocrHighlightIndex: idx }),
    setOnOpenImageModelsCallback: (cb) => set({ onOpenImageModelsCallback: cb }),

    runRetouchPreset: async (promptText, denoiseStrength) => {
      const s = get();
      const current = s.activeAsset;
      if (!current) return;
      const usable = s.installedModels.filter(
        (m) => m.role === "t2i" || m.role === "edit" || m.role === "inpaint",
      );
      const editModel = usable.find((m) => {
        const cap = getStudioModelCapability(m.family, m.role);
        return cap === "edit" || cap === "hybrid";
      });
      if (editModel) {
        get().selectModelFamily(editModel.family);
      }
      set({ promptMode: "edit", activeTool: "none" });
      await get().runEditImage({
        promptOverride: promptText,
        denoiseOverride: denoiseStrength,
      });
    },

    ...createWorkspaceGenJobActions(set, get),
  };
}
