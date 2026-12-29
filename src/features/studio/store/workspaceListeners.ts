import type { StoreApi } from "zustand";
import { tauriClient } from "@/core/ipc/tauriClient";
import { isTauriRuntime } from "../studioUtils";
import type { StudioState } from "./types";

export async function initStudioEventListeners(
  set: StoreApi<StudioState>["setState"],
  get: StoreApi<StudioState>["getState"],
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const unlisteners = await Promise.all([
    tauriClient.onStudioJobProgress((p) => {
      set((state) => {
        // Ignore background Model Hub download events so they never hijack Studio canvas.
        if (!state.activeJob || state.activeJob.jobId !== p.jobId) {
          return state;
        }
        const prev = state.activeJob;
        return {
          activeJob: {
            jobId: p.jobId,
            batchId: p.batchId ?? prev.batchId,
            phase: p.phase,
            percent: p.percent,
            currentStep: p.currentStep || prev.currentStep || 0,
            totalSteps: p.totalSteps || prev.totalSteps || 0,
            itemIndex: p.itemIndex ?? prev.itemIndex,
            itemTotal: p.itemTotal ?? prev.itemTotal,
            startedAtMs: prev.startedAtMs ?? Date.now(),
            modelLabel: prev.modelLabel,
            promptPreview: prev.promptPreview,
            width: prev.width,
            height: prev.height,
          },
        };
      });
    }),
    tauriClient.onStudioJobDone((payload) => {
      const curJob = get().activeJob;
      if (!curJob || curJob.jobId !== payload.jobId) {
        if (get().installingAcceleratorPackId) {
          set({ installingAcceleratorPackId: null });
        }
        void get().refreshModels();
        return;
      }
      const current = get().activeAsset;
      const createdList = payload.assets ?? [];
      const created = createdList[0];
      if (created) {
        const wasEdit = get().promptMode === "edit" || get().activeTool !== "none";
        const isPrintSheet = (() => {
          try {
            return JSON.parse(created.paramsJson)?.tool === "id_photo_sheet";
          } catch {
            return false;
          }
        })();
        const shouldCompare = wasEdit && current !== null && !isPrintSheet;
        const nextSession = [...get().sessionAssets];
        for (const asset of createdList) {
          if (!nextSession.some((item) => item.id === asset.id)) {
            nextSession.push(asset);
          }
        }
        set({
          activeJob: null,
          jobPreviewDataUrl: null,
          activeSessionId: created.sessionId ?? get().activeSessionId,
          sessionAssets: nextSession,
          compareBeforeAsset: wasEdit ? current : null,
          activeAsset: created,
          compareEnabled: shouldCompare,
          pendingEditDecision: shouldCompare,
          activeTool: "none",
          pendingMaskBase64: null,
          promptMode: wasEdit ? "edit" : "generate",
        });
        void tauriClient
          .studioGetLineage(created.rootAssetId)
          .then((lin) => set({ lineage: lin }))
          .catch(() => {});
      } else {
        set({ activeJob: null, jobPreviewDataUrl: null, noticeKey: "studio.batch.completed" });
      }
      void get().refreshCollections();
      void get().refreshSessions();
      void get().refreshModels();
      void get().refreshAssets();
      void get().refreshCounts();
    }),
    tauriClient.onStudioJobPreview((payload) => {
      if (get().activeJob?.jobId === payload.jobId) {
        set({ jobPreviewDataUrl: payload.dataUrl });
      }
    }),
    tauriClient.onStudioJobError((payload) => {
      const curJob = get().activeJob;
      if (!curJob || curJob.jobId !== payload.jobId) {
        return;
      }
      const isCancelled = payload.error.message.toLowerCase().includes("cancelled");
      set({
        activeJob: null,
        jobPreviewDataUrl: null,
        lastError: isCancelled ? null : payload.error,
        noticeKey: isCancelled ? "studio.job.cancelled" : null,
      });
    }),
    tauriClient.onStudioAssetsUpdated(() => {
      void get().refreshCollections();
      void get().refreshModels();
      void get().refreshAssets();
      void get().refreshCounts();
      const cur = get().activeAsset;
      if (cur) {
        void tauriClient
          .studioGetLineage(cur.rootAssetId)
          .then((lin) => set({ lineage: lin }))
          .catch(() => {});
      }
    }),
  ]);

  return () => {
    for (const fn of unlisteners) fn();
  };
}
