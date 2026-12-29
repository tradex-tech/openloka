import type { StoreApi } from "zustand";
import { tauriClient } from "@/core/ipc/tauriClient";
import { findAcceleratorPackForFamily } from "../acceleratorMatch";
import { toAppError, type StudioState, type StudioWorkspaceSlice } from "./types";

type WorkspaceGenJobActionKeys =
  | "generateImage"
  | "generateVideo"
  | "extractVideoFrame"
  | "runEditImage"
  | "startBatch"
  | "cancelActiveJob";

export function createWorkspaceGenJobActions(
  set: StoreApi<StudioState>["setState"],
  get: StoreApi<StudioState>["getState"],
): Pick<StudioWorkspaceSlice, WorkspaceGenJobActionKeys> {
  return {
    generateImage: async () => {
      const s = get();
      const trimmed = s.prompt.trim();
      if (!trimmed) {
        set({ noticeKey: "studio.notice.enterPromptFirst" });
        return;
      }
      const matched =
        s.installedModels.find(
          (m) => m.family === s.selectedModelFamily || m.id === s.selectedModelFamily,
        ) ?? s.installedModels.find((m) => m.role === "t2i");
      if (!matched) {
        set({ noticeKey: "studio.notice.noImageModelInstalled" });
        return;
      }
      const matchedPack = findAcceleratorPackForFamily(s.acceleratorPacks, matched.family);
      const useTurbo = Boolean(matchedPack?.installed && s.useAcceleratorLora);
      const effectiveTotalSteps = useTurbo ? matchedPack!.recommendedSteps : s.steps;
      const colId =
        s.viewMode === "library" && !["all", "inbox", "favorites"].includes(s.libraryScope)
          ? s.libraryScope
          : null;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioGenerateImage({
          modelId: matched.id,
          prompt: trimmed,
          negativePrompt: s.negativePrompt.trim() || null,
          referenceAssetId: s.referenceAsset?.id ?? null,
          width: s.width,
          height: s.height,
          steps: effectiveTotalSteps,
          cfgScale: useTurbo ? matchedPack!.recommendedCfg : s.cfgScale,
          sampler: s.sampler,
          seed: s.seedLocked && s.seed !== null ? BigInt(Math.round(s.seed)) : null,
          batchCount: s.batchCount,
          denoiseStrength: s.referenceAsset ? s.denoiseStrength : null,
          collectionId: colId,
          sessionId: s.activeSessionId,
          useAcceleratorLora: useTurbo,
        });
        set({
          activeJob: {
            jobId,
            phase: "loading_model",
            percent: 5,
            currentStep: 0,
            totalSteps: effectiveTotalSteps,
            startedAtMs: Date.now(),
            modelLabel: matched.displayName,
            promptPreview: trimmed,
            width: s.width,
            height: s.height,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    generateVideo: async ({
      modelId,
      sourceAssetId,
      width,
      height,
      frames,
      fps,
      interpolateFactor,
    }) => {
      const s = get();
      const trimmed = s.prompt.trim();
      if (!trimmed) {
        set({ noticeKey: "studio.notice.enterPromptFirst" });
        return;
      }
      const matched =
        s.installedModels.find((m) => m.id === modelId || m.family === modelId) ??
        s.installedModels.find((m) => m.role === "video");
      if (!matched) {
        set({ noticeKey: "studio.video.noModelInstalled" });
        return;
      }
      const matchedPack = findAcceleratorPackForFamily(s.acceleratorPacks, matched.family);
      const useTurbo = Boolean(matchedPack?.installed && s.useAcceleratorLora);
      const effectiveTotalSteps = useTurbo ? matchedPack!.recommendedSteps : s.steps;
      const colId =
        s.viewMode === "library" && !["all", "inbox", "favorites"].includes(s.libraryScope)
          ? s.libraryScope
          : null;
      try {
        set({ lastError: null, noticeKey: null });
        const jobId = await tauriClient.studioGenerateVideo({
          modelId: matched.id,
          prompt: trimmed,
          negativePrompt: s.negativePrompt.trim() || null,
          sourceAssetId: sourceAssetId ?? null,
          width,
          height,
          frames,
          fps,
          steps: effectiveTotalSteps,
          cfgScale: useTurbo ? matchedPack!.recommendedCfg : s.cfgScale,
          seed: s.seedLocked && s.seed !== null ? BigInt(Math.round(s.seed)) : null,
          collectionId: colId,
          sessionId: s.activeSessionId,
          interpolateFactor: interpolateFactor && interpolateFactor > 1 ? interpolateFactor : null,
          useAcceleratorLora: useTurbo,
        });
        set({
          activeJob: {
            jobId,
            phase: "loading_model",
            percent: 5,
            currentStep: 0,
            totalSteps: effectiveTotalSteps,
            startedAtMs: Date.now(),
            modelLabel: matched.displayName,
            promptPreview: trimmed,
            width,
            height,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    extractVideoFrame: async (videoAssetId, pngDataUrl, timestampMs) => {
      try {
        set({ lastError: null });
        const frameAsset = await tauriClient.studioExtractVideoFrame({
          videoAssetId,
          pngBase64: pngDataUrl,
          timestampMs,
        });
        await get().openAssetInCanvas(frameAsset);
        await get().refreshCounts();
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    runEditImage: async (opts) => {
      const s = get();
      const current = s.activeAsset;
      if (!current) return;
      const isOutpaint = opts?.outpaint !== undefined && opts?.outpaint !== null;
      const effectivePrompt = (opts?.promptOverride ?? s.prompt).trim();
      if (!isOutpaint && !effectivePrompt) {
        set({ noticeKey: "studio.notice.enterPromptFirst" });
        return;
      }
      const preferEdit = !isOutpaint;
      const matched =
        s.installedModels.find(
          (m) => m.family === s.selectedModelFamily || m.id === s.selectedModelFamily,
        ) ??
        (preferEdit ? s.installedModels.find((m) => m.role === "edit") : undefined) ??
        s.installedModels.find((m) => m.role === "inpaint" || m.role === "t2i");
      if (!matched) {
        set({ noticeKey: "studio.notice.noImageModelInstalled" });
        return;
      }
      try {
        set({
          lastError: null,
          noticeKey: null,
          lastUsedMaskBase64: opts?.maskBase64 ?? null,
          lastMaskPrompt: opts?.maskBase64 ? effectivePrompt : "",
          lastEditWasMasked: Boolean(opts?.maskBase64),
          savedPromptBeforeAnnotate: opts?.maskBase64 ? null : s.savedPromptBeforeAnnotate,
        });
        const isMasked = Boolean(opts?.maskBase64);
        const effectiveDenoise =
          opts?.denoiseOverride ?? (isMasked ? s.inpaintDenoiseStrength : s.denoiseStrength);
        const matchedPack = findAcceleratorPackForFamily(s.acceleratorPacks, matched.family);
        const useTurbo = Boolean(matchedPack?.installed && s.useAcceleratorLora);
        const effectiveTotalSteps = useTurbo ? matchedPack!.recommendedSteps : s.steps;
        const jobId = await tauriClient.studioEditImage({
          assetId: current.id,
          modelId: matched.id,
          prompt: effectivePrompt,
          negativePrompt: s.negativePrompt.trim() || null,
          referenceAssetId: s.referenceAsset?.id ?? null,
          maskBase64: opts?.maskBase64 ?? null,
          outpaint: opts?.outpaint ?? null,
          steps: effectiveTotalSteps,
          cfgScale: useTurbo ? matchedPack!.recommendedCfg : s.cfgScale,
          denoiseStrength: effectiveDenoise,
          seed: s.seedLocked && s.seed !== null ? BigInt(Math.round(s.seed)) : null,
          featherPx: s.featherPx,
          useAcceleratorLora: useTurbo,
        });
        set({
          activeJob: {
            jobId,
            phase: "loading_model",
            percent: 5,
            currentStep: 0,
            totalSteps: effectiveTotalSteps,
            startedAtMs: Date.now(),
            modelLabel: matched.displayName,
            promptPreview: effectivePrompt,
            width: opts?.outpaint?.targetWidth ?? current.width,
            height: opts?.outpaint?.targetHeight ?? current.height,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    startBatch: async (params) => {
      try {
        set({ lastError: null, noticeKey: null });
        const batchId = await tauriClient.studioStartBatch(params);
        set({
          activeJob: {
            jobId: batchId,
            batchId,
            phase: "batch_processing",
            percent: 0,
            currentStep: 0,
            totalSteps: params.paths.length,
            itemIndex: 0,
            itemTotal: params.paths.length,
          },
        });
      } catch (err) {
        set({ lastError: toAppError(err) });
      }
    },

    cancelActiveJob: async () => {
      const job = get().activeJob;
      if (!job) return;
      try {
        await tauriClient.studioCancelJob(job.jobId);
      } catch {
        // Ignore cancel race.
      }
    },
  };
}
