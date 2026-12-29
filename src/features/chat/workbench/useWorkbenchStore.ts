import { create } from "zustand";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { EngineRecord, ModelRecord, ScanSummary } from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";

interface WorkbenchState {
  models: ModelRecord[];
  engines: EngineRecord[];
  loaded: boolean;
  scanning: boolean;
  lastScanSummary: ScanSummary | null;
  scanError: string | null;
  refresh: () => Promise<void>;
  scanExternal: () => Promise<void>;
}

export const useWorkbenchStore = create<WorkbenchState>((set, get) => ({
  models: [],
  engines: [],
  loaded: false,
  scanning: false,
  lastScanSummary: null,
  scanError: null,

  refresh: async () => {
    if (!isTauriRuntime()) return;
    try {
      const [models, engines] = await Promise.all([
        tauriClient.listModels(),
        tauriClient.listEngines(),
      ]);
      set({ models, engines, loaded: true });
    } catch {
      set({ loaded: true });
    }
  },

  scanExternal: async () => {
    if (!isTauriRuntime() || get().scanning) return;
    set({ scanning: true, scanError: null });
    try {
      const summary = await tauriClient.scanModels(true);
      set({ lastScanSummary: summary });
      await get().refresh();
    } catch (err) {
      set({
        scanError: err instanceof Error ? err.message : "ERR_INTERNAL",
      });
    } finally {
      set({ scanning: false });
    }
  },
}));
