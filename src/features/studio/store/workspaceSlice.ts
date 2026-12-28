import { tauriClient } from "@/core/ipc/tauriClient";
import { getStudioModelCapability } from "@/features/models/studioCapability";
import { findAcceleratorPackForFamily } from "../acceleratorMatch";
import { isTauriRuntime } from "../studioUtils";
import { toAppError, type StudioSliceCreator, type StudioWorkspaceSlice } from "./types";

export const createWorkspaceSlice: StudioSliceCreator<StudioWorkspaceSlice> = (set, get) => ({
  activeAsset: null,
  sessionAssets: [],
  compareBeforeAsset: null,
  compareEnabled: false,
  pendingEditDecision: false,
  jobPreviewDataUrl: null,
  lineage: [],

  activeTool: "none",
  promptMode: "generate",
  pendingMaskBase64: null,
  pendingOutpaint: null,
  savedPromptBeforeAnnotate: null,
  lastUsedMaskBase64: null,
  lastMaskPrompt: "",
  lastEditWasMasked: false,
  cutoutBg: "checkerboard",
  batchModalOpen: false,

  ocrResult: null,
  ocrAssetId: null,
  ocrLoading: false,
  ocrHighlightIndex: null,
  onOpenImageModelsCallback: null,

  activeJob: null,
  lastError: null,
  noticeKey: null,

  hydrate: async () => {
    if (!isTauriRuntime()) return;
    set({ loading: true });
    try {
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    } finally {
      set({ loading: false });
    }
  },

  initListeners: async () => {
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
  },

  acceptEditDecision: () =>
    set({
      pendingEditDecision: false,
      compareEnabled: false,
      lastUsedMaskBase64: null,
      lastMaskPrompt: "",
      lastEditWasMasked: false,
    }),

  revertEditDecision: async () => {
    const current = get().activeAsset;
    const before = get().compareBeforeAsset;
    if (!current || !before) {
      set({
        pendingEditDecision: false,
        compareEnabled: false,
        lastUsedMaskBase64: null,
        lastMaskPrompt: "",
        lastEditWasMasked: false,
      });
      return;
    }
    try {
      await tauriClient.studioDeleteAsset(current.id, true);
      set((s) => ({
        activeAsset: before,
        compareBeforeAsset: null,
        compareEnabled: false,
        pendingEditDecision: false,
        lastUsedMaskBase64: null,
        lastMaskPrompt: "",
        lastEditWasMasked: false,
        sessionAssets: s.sessionAssets.filter((a) => a.id !== current.id),
        lineage: s.lineage.filter((a) => a.id !== current.id),
      }));
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  retryEditWithMask: async () => {
    const current = get().activeAsset;
    const before = get().compareBeforeAsset;
    const mask = get().lastUsedMaskBase64;
    const savedMaskPrompt = get().lastMaskPrompt;
    if (!current || !before || !mask) {
      await get().revertEditDecision();
      return;
    }
    try {
      await tauriClient.studioDeleteAsset(current.id, true);
      set((s) => ({
        activeAsset: before,
        compareBeforeAsset: null,
        compareEnabled: false,
        pendingEditDecision: false,
        activeTool: "annotate",
        promptMode: "edit",
        pendingMaskBase64: mask,
        prompt: savedMaskPrompt,
        savedPromptBeforeAnnotate: null,
        sessionAssets: s.sessionAssets.filter((a) => a.id !== current.id),
        lineage: s.lineage.filter((a) => a.id !== current.id),
      }));
      await Promise.all([
        get().refreshCollections(),
        get().refreshSessions(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  exitAnnotate: () =>
    set((s) => ({
      activeTool: "none",
      pendingMaskBase64: null,
      prompt: s.savedPromptBeforeAnnotate !== null ? s.savedPromptBeforeAnnotate : s.prompt,
      savedPromptBeforeAnnotate: null,
    })),

  newCanvas: () =>
    set({
      viewMode: "canvas",
      activeSessionId: null,
      activeAsset: null,
      sessionAssets: [],
      compareBeforeAsset: null,
      compareEnabled: false,
      pendingEditDecision: false,
      jobPreviewDataUrl: null,
      referenceAsset: null,
      lineage: [],
      activeTool: "none",
      promptMode: "generate",
      pendingMaskBase64: null,
      savedPromptBeforeAnnotate: null,
      lastUsedMaskBase64: null,
      lastMaskPrompt: "",
      lastEditWasMasked: false,
      ocrResult: null,
      ocrAssetId: null,
      ocrHighlightIndex: null,
      lastError: null,
    }),

  backToCanvas: () => set({ viewMode: "canvas" }),

  openAssetInCanvas: async (asset) => {
    set((s) => ({
      viewMode: "canvas",
      activeAsset: asset,
      sessionAssets: s.sessionAssets.some((a) => a.id === asset.id)
        ? s.sessionAssets
        : [...s.sessionAssets, asset],
      activeTool: "none",
      promptMode: "edit",
      pendingEditDecision: false,
      pendingMaskBase64: null,
      savedPromptBeforeAnnotate: null,
      ocrResult: null,
      ocrAssetId: null,
      ocrHighlightIndex: null,
      lastError: null,
    }));
    if (!isTauriRuntime()) return;
    try {
      const lin = await tauriClient.studioGetLineage(asset.rootAssetId);
      const parent = asset.parentAssetId
        ? lin.find((a) => a.id === asset.parentAssetId) ?? null
        : null;
      set({
        lineage: lin,
        compareBeforeAsset: parent,
        compareEnabled: false,
      });
    } catch {
      set({ lineage: [asset], compareBeforeAsset: null, compareEnabled: false });
    }
  },

  selectSessionAsset: async (asset) => {
    set({
      viewMode: "canvas",
      activeAsset: asset,
      activeTool: "none",
      pendingEditDecision: false,
      pendingMaskBase64: null,
      savedPromptBeforeAnnotate: null,
      ocrResult: null,
      ocrAssetId: null,
      ocrHighlightIndex: null,
      lastError: null,
    });
    if (!isTauriRuntime()) return;
    try {
      const lin = await tauriClient.studioGetLineage(asset.rootAssetId);
      const parent = asset.parentAssetId
        ? lin.find((a) => a.id === asset.parentAssetId) ?? null
        : null;
      set({ lineage: lin, compareBeforeAsset: parent, compareEnabled: false });
    } catch {
      set({ lineage: [asset], compareBeforeAsset: null, compareEnabled: false });
    }
  },

  selectLineageVersion: (asset) => {
    const lin = get().lineage;
    const parent = asset.parentAssetId
      ? lin.find((a) => a.id === asset.parentAssetId) ?? null
      : null;
    set({
      viewMode: "canvas",
      activeAsset: asset,
      compareBeforeAsset: parent,
      compareEnabled: false,
      pendingEditDecision: false,
      activeTool: "none",
      pendingMaskBase64: null,
      savedPromptBeforeAnnotate: null,
    });
  },

  setCompareEnabled: (enabled) => set({ compareEnabled: enabled }),

  setActiveTool: (tool) =>
    set((s) => {
      if (tool === "annotate" && s.activeTool !== "annotate") {
        return {
          activeTool: "annotate",
          promptMode: "edit",
          compareEnabled: false,
          pendingEditDecision: false,
          savedPromptBeforeAnnotate: s.prompt,
          prompt: "",
        };
      }
      if (tool !== "annotate" && s.activeTool === "annotate") {
        return {
          activeTool: tool,
          promptMode: tool === "outpaint" ? "edit" : s.promptMode,
          pendingEditDecision: false,
          pendingMaskBase64: null,
          prompt: s.savedPromptBeforeAnnotate !== null ? s.savedPromptBeforeAnnotate : s.prompt,
          savedPromptBeforeAnnotate: null,
        };
      }
      return {
        activeTool: tool,
        promptMode: tool === "outpaint" ? "edit" : s.promptMode,
        pendingEditDecision: tool !== "none" ? false : s.pendingEditDecision,
        pendingMaskBase64: tool === "annotate" ? s.pendingMaskBase64 : null,
      };
    }),

  setPromptMode: (promptMode) => {
    const s = get();
    if (promptMode === "edit") {
      const usable = s.installedModels.filter(
        (m) => m.role === "t2i" || m.role === "edit" || m.role === "inpaint",
      );
      const current = usable.find(
        (m) => m.family === s.selectedModelFamily || m.id === s.selectedModelFamily,
      );
      const curCap = current ? getStudioModelCapability(current.family, current.role) : "t2i";
      if (curCap === "t2i") {
        const better = usable.find((m) => {
          const cap = getStudioModelCapability(m.family, m.role);
          return cap === "edit" || cap === "hybrid";
        });
        if (better) {
          get().selectModelFamily(better.family);
        }
      }
    }
    set({ promptMode });
  },

  setPendingMaskBase64: (mask) => set({ pendingMaskBase64: mask }),
  setPendingOutpaint: (spec) => set({ pendingOutpaint: spec }),
  setCutoutBg: (bg) => set({ cutoutBg: bg }),
  setBatchModalOpen: (open) => set({ batchModalOpen: open }),
  clearError: () => set({ lastError: null }),
  showNotice: (key) => set({ noticeKey: key }),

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

  generateVideo: async ({ modelId, sourceAssetId, width, height, frames, fps, interpolateFactor }) => {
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
});
