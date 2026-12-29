import { tauriClient } from "@/core/ipc/tauriClient";
import { getStudioModelCapability } from "@/features/models/studioCapability";
import { isTauriRuntime } from "../studioUtils";
import { toAppError, type StudioSliceCreator, type StudioWorkspaceSlice } from "./types";
import { createWorkspaceJobActions } from "./workspaceJobs";
import { initStudioEventListeners } from "./workspaceListeners";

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

  initListeners: () => initStudioEventListeners(set, get),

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

  ...createWorkspaceJobActions(set, get),
});
