import { create } from "zustand";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  ComputeLanesSnapshot,
  LaunchPlan,
  PlanOverrides,
  RuntimeStatus,
  StudioRuntimeStatus,
} from "@/core/types/ipc";

export interface FallbackNotice {
  level: number;
  reasonCode: string;
  previousPlan: LaunchPlan;
  nextPlan: LaunchPlan;
}

interface EngineInstallProgressEvent {
  releaseId: string;
  downloadedBytes: number;
  totalBytes: number;
  phase: string;
}

const INITIAL_STATUS: RuntimeStatus = {
  state: "idle",
  activeModelId: null,
  activeModelName: null,
  activeEngineId: null,
  activeProfile: null,
  plan: null,
  lastError: null,
  idleSecondsRemaining: null,
  supportsVision: false,
};

const INITIAL_STUDIO_STATUS: StudioRuntimeStatus = {
  active: false,
  busy: false,
  modelId: null,
  modelName: null,
  idleSecondsRemaining: null,
  backend: null,
};

interface RuntimeStoreState {
  status: RuntimeStatus;
  studioStatus: StudioRuntimeStatus;
  lanes: ComputeLanesSnapshot | null;
  selectedModelId: string;
  overrides: PlanOverrides;
  previewPlan: LaunchPlan | null;
  loadingPlan: boolean;
  starting: boolean;
  engineBootstrapPercent: number | null;
  error: string | null;
  errorDetail: string | null;
  fallbackNotice: FallbackNotice | null;
  setSelectedModelId: (modelId: string) => void;
  setOverrides: (next: PlanOverrides) => void;
  refreshStatus: () => Promise<void>;
  refreshStudioStatus: () => Promise<void>;
  refreshLanes: (forceRefresh?: boolean) => Promise<void>;
  unloadStudioRuntime: () => Promise<void>;
  recomputePlan: (modelId?: string, overrides?: PlanOverrides) => Promise<void>;
  startModel: (modelId?: string) => Promise<boolean>;
  stopModel: () => Promise<void>;
  dismissFallback: () => void;
  initListeners: () => Promise<() => void>;
}

function errCodeOrMsg(err: unknown): string {
  if (isAppErrorPayload(err)) return err.code;
  return err instanceof Error ? err.message : "ERR_INTERNAL";
}

function errDetail(err: unknown): string | null {
  if (!isAppErrorPayload(err) || !err.message) return null;
  const lines = err.message
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (lines.length === 0) return null;
  const keywords = ["auxiliary", "dflash", "mtp", "failed", "error", "cannot", "unknown", "exited"];
  const picked =
    lines.find((l) => keywords.some((k) => l.toLowerCase().includes(k))) ?? lines[lines.length - 1];
  return picked.length > 240 ? `${picked.slice(0, 237)}...` : picked;
}

export const useRuntimeStore = create<RuntimeStoreState>((set, get) => ({
  status: INITIAL_STATUS,
  studioStatus: INITIAL_STUDIO_STATUS,
  lanes: null,
  selectedModelId: "",
  overrides: {},
  previewPlan: null,
  loadingPlan: false,
  starting: false,
  engineBootstrapPercent: null,
  error: null,
  errorDetail: null,
  fallbackNotice: null,

  setSelectedModelId: (modelId) => {
    set({ selectedModelId: modelId, overrides: {}, error: null, errorDetail: null });
    if (modelId) {
      void get().recomputePlan(modelId, {});
    } else {
      set({ previewPlan: null });
    }
  },

  setOverrides: (next) => {
    set({ overrides: next });
    const mid = get().selectedModelId;
    if (mid) {
      void get().recomputePlan(mid, next);
    }
  },

  refreshStatus: async () => {
    try {
      const status = await tauriClient.getRuntimeStatus();
      set({ status });
      if (status.activeModelId && !get().selectedModelId) {
        set({ selectedModelId: status.activeModelId });
        if (status.plan) set({ previewPlan: status.plan });
      }
    } catch {
      // ignore on cold startup outside Tauri
    }
    void get().refreshStudioStatus();
    void get().refreshLanes();
  },

  refreshStudioStatus: async () => {
    try {
      const studioStatus = await tauriClient.studioGetRuntimeStatus();
      set({ studioStatus });
    } catch {
      // ignore outside Tauri
    }
  },

  refreshLanes: async (forceRefresh = false) => {
    try {
      const lanes = await tauriClient.getComputeLanesSnapshot(forceRefresh);
      set({ lanes });
    } catch {
      // ignore outside Tauri
    }
  },

  unloadStudioRuntime: async () => {
    try {
      await tauriClient.studioUnloadRuntime();
      set({ studioStatus: INITIAL_STUDIO_STATUS });
      void get().refreshLanes();
    } catch {
      // ignore
    }
  },

  recomputePlan: async (modelId, overrides) => {
    const mid = modelId ?? get().selectedModelId;
    const ov = overrides ?? get().overrides;
    if (!mid) return;
    set({ loadingPlan: true, error: null, errorDetail: null });
    try {
      const plan = await tauriClient.computeLaunchPlan(mid, ov);
      set({ previewPlan: plan });
    } catch (err) {
      set({ error: errCodeOrMsg(err), errorDetail: errDetail(err) });
    } finally {
      set({ loadingPlan: false });
    }
  },

  startModel: async (modelId) => {
    const mid = modelId ?? get().selectedModelId;
    if (!mid) return false;
    set({
      starting: true,
      engineBootstrapPercent: null,
      error: null,
      errorDetail: null,
      selectedModelId: mid,
    });
    try {
      const status = await tauriClient.startModel(mid, get().overrides);
      set({ status, previewPlan: status.plan ?? get().previewPlan, errorDetail: null });
      void get().refreshLanes();
      return true;
    } catch (err) {
      set({ error: errCodeOrMsg(err), errorDetail: errDetail(err) });
      return false;
    } finally {
      set({ starting: false, engineBootstrapPercent: null });
    }
  },

  stopModel: async () => {
    set({ error: null, errorDetail: null });
    try {
      const status = await tauriClient.stopModel();
      set({ status });
      void get().refreshLanes();
    } catch (err) {
      set({ error: errCodeOrMsg(err), errorDetail: errDetail(err) });
    }
  },

  dismissFallback: () => set({ fallbackNotice: null }),

  initListeners: async () => {
    const un1 = await tauriClient.listen<RuntimeStatus>("runtime://status", (status) => {
      set({ status });
      void get().refreshLanes();
    });
    const un2 = await tauriClient.listen<FallbackNotice>("runtime://fallback", (notice) => {
      set({ fallbackNotice: notice, previewPlan: notice.nextPlan });
    });
    const un3 = await tauriClient.onStudioRuntimeStatus((studioStatus) => {
      set({ studioStatus });
      void get().refreshLanes();
    });
    const un4 = await tauriClient.listen("runtime://lanes-changed", () => {
      void get().refreshLanes();
    });
    const un5 = await tauriClient.listen<EngineInstallProgressEvent>(
      "engine://install-progress",
      (evt) => {
        if (evt.phase === "done") {
          set({ engineBootstrapPercent: null });
          return;
        }
        const pct =
          evt.phase === "extracting"
            ? 95
            : evt.phase === "verifying"
              ? 90
              : evt.totalBytes > 0
                ? Math.min(89, Math.round((evt.downloadedBytes * 100) / evt.totalBytes))
                : 0;
        if (get().starting) {
          set({ engineBootstrapPercent: pct });
        }
      },
    );
    return () => {
      un1();
      un2();
      un3();
      un4();
      un5();
    };
  },
}));
