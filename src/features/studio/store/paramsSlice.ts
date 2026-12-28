import { tauriClient } from "@/core/ipc/tauriClient";
import { isTauriRuntime } from "../studioUtils";
import { computeQualityParams, STUDIO_MODEL_PRESETS } from "./presets";
import { toAppError, type StudioParamsSlice, type StudioSliceCreator } from "./types";

export const createParamsSlice: StudioSliceCreator<StudioParamsSlice> = (set, get) => ({
  installedModels: [],
  acceleratorPacks: [],
  useAcceleratorLora: true,
  installingAcceleratorPackId: null,
  enhancingPrompt: false,
  prompt: "",
  negativePrompt: "",
  aspectRatio: "1:1",
  qualityPreset: "balanced",
  batchCount: 1,
  selectedModelFamily: "qwen-image",
  width: 1024,
  height: 1024,
  lockAspect: true,
  steps: 20,
  cfgScale: 4.0,
  sampler: "euler",
  seed: null,
  seedLocked: false,
  denoiseStrength: 0.75,
  inpaintDenoiseStrength: 0.9,
  featherPx: 16,
  referenceAsset: null,

  refreshModels: async () => {
    if (!isTauriRuntime()) return;
    const list = await tauriClient.studioListModels();
    const curFam = get().selectedModelFamily;
    const usable = list.filter(
      (m) => m.role === "t2i" || m.role === "edit" || m.role === "inpaint",
    );
    const pool = usable.length > 0 ? usable : list;
    set({ installedModels: list });
    if (pool.length > 0 && !pool.some((m) => m.family === curFam || m.id === curFam)) {
      const firstGen = pool.find((m) => m.role === "t2i" || m.role === "edit") ?? pool[0];
      get().selectModelFamily(firstGen.family);
    }
    void get().refreshAcceleratorPacks();
  },

  refreshAcceleratorPacks: async () => {
    if (!isTauriRuntime()) return;
    try {
      const packs = await tauriClient.studioListAcceleratorPacks();
      set({ acceleratorPacks: packs });
    } catch {
      // ignore on older mock runtimes
    }
  },

  setUseAcceleratorLora: (useAcceleratorLora) => set({ useAcceleratorLora }),

  installAcceleratorPack: async (packId) => {
    if (!isTauriRuntime()) return;
    try {
      set({ lastError: null, noticeKey: null, installingAcceleratorPackId: packId });
      await tauriClient.studioInstallAcceleratorPack(packId);
    } catch (err) {
      set({ lastError: toAppError(err), installingAcceleratorPackId: null });
    }
  },

  removeAcceleratorPack: async (packId) => {
    if (!isTauriRuntime()) return;
    try {
      set({ lastError: null });
      await tauriClient.studioRemoveAcceleratorPack(packId);
      await get().refreshAcceleratorPacks();
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  setPrompt: (prompt) => set({ prompt }),
  setNegativePrompt: (negativePrompt) => set({ negativePrompt }),
  setAspectRatio: (aspectRatio) => {
    const s = get();
    const next = computeQualityParams(s.selectedModelFamily, aspectRatio, s.qualityPreset);
    set({ aspectRatio, width: next.width, height: next.height, steps: next.steps });
  },
  setQualityPreset: (qualityPreset) => {
    const s = get();
    const next = computeQualityParams(s.selectedModelFamily, s.aspectRatio, qualityPreset);
    set({ qualityPreset, width: next.width, height: next.height, steps: next.steps });
  },
  setBatchCount: (batchCount) => set({ batchCount }),
  selectModelFamily: (family) => {
    const s = get();
    const preset = STUDIO_MODEL_PRESETS.find((p) => p.family === family);
    if (!preset) {
      set({ selectedModelFamily: family });
      return;
    }
    const next = computeQualityParams(preset.family, s.aspectRatio, s.qualityPreset);
    set({
      selectedModelFamily: preset.family,
      width: next.width,
      height: next.height,
      steps: next.steps,
      cfgScale: preset.cfg,
      sampler: preset.sampler,
    });
  },
  resetModelDefaults: () => {
    const family = get().selectedModelFamily;
    get().selectModelFamily(family);
  },
  setDimensions: (width, height) => set({ width, height }),
  setLockAspect: (lockAspect) => set({ lockAspect }),
  setSteps: (steps) => set({ steps }),
  setCfgScale: (cfgScale) => set({ cfgScale }),
  setSampler: (sampler) => set({ sampler }),
  setSeed: (seed) => set({ seed }),
  setSeedLocked: (seedLocked) => set({ seedLocked }),
  setDenoiseStrength: (denoiseStrength) => set({ denoiseStrength }),
  setInpaintDenoiseStrength: (inpaintDenoiseStrength) => set({ inpaintDenoiseStrength }),
  setFeatherPx: (featherPx) => set({ featherPx }),
  setReferenceAsset: (referenceAsset) => set({ referenceAsset }),

  applyRemix: (asset) => {
    let parsed: Record<string, unknown> = {};
    try {
      parsed = JSON.parse(asset.paramsJson) as Record<string, unknown>;
    } catch {
      parsed = {};
    }
    set({
      viewMode: "canvas",
      prompt: asset.prompt ?? "",
      negativePrompt: asset.negativePrompt ?? "",
      width: asset.width || 1024,
      height: asset.height || 1024,
      steps: typeof parsed.steps === "number" ? parsed.steps : get().steps,
      cfgScale: typeof parsed.cfg === "number" ? parsed.cfg : get().cfgScale,
      seed: typeof parsed.seed === "number" ? parsed.seed : null,
      seedLocked: typeof parsed.seed === "number",
      inspectedAsset: null,
      noticeKey: "studio.remixLoaded",
    });
  },

  attachReferenceFromPath: async (sourcePath) => {
    try {
      const asset = await tauriClient.studioImportImage(sourcePath, null);
      set({ referenceAsset: asset });
      await Promise.all([
        get().refreshCollections(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  enhancePrompt: async (mode) => {
    const raw = get().prompt.trim();
    if (!raw) {
      set({ noticeKey: "studio.notice.enterPromptFirst" });
      return;
    }
    set({ enhancingPrompt: true, lastError: null, noticeKey: null });
    try {
      const enhanced = await tauriClient.studioEnhancePrompt({
        rawPrompt: raw,
        mode,
        targetFamily: get().selectedModelFamily,
      });
      set({ prompt: enhanced, noticeKey: "studio.notice.promptEnhanced" });
    } catch (err) {
      set({ lastError: toAppError(err) });
    } finally {
      set({ enhancingPrompt: false });
    }
  },
});
