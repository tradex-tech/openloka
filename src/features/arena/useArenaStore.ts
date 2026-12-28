import { create } from "zustand";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  ArenaEntryUpdateEvent,
  ArenaPromptPreset,
  ArenaRun,
  ArenaRunDoneEvent,
  ArenaScorecardBundle,
  ArenaTokenEvent,
  ModelRecord,
  ThinkingBudget,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";

interface ArenaState {
  presets: ArenaPromptPreset[];
  models: ModelRecord[];
  runs: ArenaRun[];
  activeRunId: string | null;
  selectedModelIds: string[];
  prompt: string;
  systemPrompt: string;
  maxTokens: number;
  temperature: number;
  thinkingBudget: ThinkingBudget;
  runningRunId: string | null;
  scorecardBundle: ArenaScorecardBundle | null;
  scorecardOpen: boolean;
  error: string | null;
  loading: boolean;
  hydrate: () => Promise<void>;
  initListeners: () => Promise<() => void>;
  setPrompt: (prompt: string) => void;
  setSystemPrompt: (systemPrompt: string) => void;
  setMaxTokens: (maxTokens: number) => void;
  setTemperature: (temperature: number) => void;
  setThinkingBudget: (budget: ThinkingBudget) => void;
  toggleModelId: (modelId: string) => void;
  selectRun: (runId: string | null) => void;
  startRun: () => Promise<void>;
  cancelRun: () => Promise<void>;
  setWinner: (runId: string, modelId: string | null) => Promise<void>;
  deleteRun: (runId: string) => Promise<void>;
  openScorecard: (runId: string) => Promise<void>;
  closeScorecard: () => void;
  clearError: () => void;
}

function errMsg(err: unknown): string {
  if (isAppErrorPayload(err)) return err.message;
  if (err instanceof Error) return err.message;
  return String(err);
}

export const useArenaStore = create<ArenaState>((set, get) => ({
  presets: [],
  models: [],
  runs: [],
  activeRunId: null,
  selectedModelIds: [],
  prompt: "",
  systemPrompt: "",
  maxTokens: 512,
  temperature: 0.2,
  thinkingBudget: "off",
  runningRunId: null,
  scorecardBundle: null,
  scorecardOpen: false,
  error: null,
  loading: false,

  async hydrate() {
    if (!isTauriRuntime()) return;
    set({ loading: true, error: null });
    try {
      const [presets, runs, models] = await Promise.all([
        tauriClient.arenaGetPresets(),
        tauriClient.arenaListRuns(50),
        tauriClient.listModels(),
      ]);
      const currentSelected = get().selectedModelIds;
      const validIds = new Set(models.map((m) => m.id));
      const kept = currentSelected.filter((id) => validIds.has(id));
      const defaultSelected =
        kept.length > 0 ? kept : models.slice(0, Math.min(2, models.length)).map((m) => m.id);
      set({
        presets,
        runs,
        models,
        selectedModelIds: defaultSelected,
        prompt: get().prompt || presets[0]?.prompt || "",
        loading: false,
      });
    } catch (err) {
      set({ loading: false, error: errMsg(err) });
    }
  },

  async initListeners() {
    if (!isTauriRuntime()) return () => {};
    const unsubs = await Promise.all([
      tauriClient.listen<ArenaEntryUpdateEvent>("arena://entry-update", (ev) => {
        set((state) => ({
          runs: state.runs.map((run) => {
            if (run.id !== ev.runId) return run;
            return {
              ...run,
              entries: run.entries.map((e) => (e.id === ev.entry.id ? ev.entry : e)),
            };
          }),
        }));
      }),
      tauriClient.listen<ArenaTokenEvent>("arena://token", (ev) => {
        set((state) => ({
          runs: state.runs.map((run) => {
            if (run.id !== ev.runId) return run;
            return {
              ...run,
              entries: run.entries.map((e) => {
                if (e.id !== ev.entryId) return e;
                return {
                  ...e,
                  outputText: e.outputText + ev.contentDelta,
                  thinkingText: ev.thinkingDelta
                    ? (e.thinkingText ?? "") + ev.thinkingDelta
                    : e.thinkingText,
                };
              }),
            };
          }),
        }));
      }),
      tauriClient.listen<ArenaRunDoneEvent>("arena://run-done", (ev) => {
        set((state) => ({
          runningRunId: state.runningRunId === ev.runId ? null : state.runningRunId,
        }));
      }),
    ]);
    return () => {
      for (const fn of unsubs) fn();
    };
  },

  setPrompt: (prompt) => set({ prompt }),
  setSystemPrompt: (systemPrompt) => set({ systemPrompt }),
  setMaxTokens: (maxTokens) => set({ maxTokens }),
  setTemperature: (temperature) => set({ temperature }),
  setThinkingBudget: (thinkingBudget) => set({ thinkingBudget }),

  toggleModelId: (modelId) => {
    set((state) => {
      if (state.selectedModelIds.includes(modelId)) {
        return { selectedModelIds: state.selectedModelIds.filter((id) => id !== modelId) };
      }
      if (state.selectedModelIds.length >= 6) return state;
      return { selectedModelIds: [...state.selectedModelIds, modelId] };
    });
  },

  selectRun: (activeRunId) => set({ activeRunId, error: null }),

  async startRun() {
    const { prompt, systemPrompt, selectedModelIds, maxTokens, temperature, thinkingBudget } =
      get();
    if (!prompt.trim() || selectedModelIds.length === 0) return;
    set({ error: null });
    try {
      const run = await tauriClient.arenaStartRun({
        prompt: prompt.trim(),
        systemPrompt: systemPrompt.trim() ? systemPrompt.trim() : null,
        modelIds: selectedModelIds,
        maxTokens,
        temperature,
        thinkingBudget,
      });
      set((state) => ({
        runs: [run, ...state.runs],
        activeRunId: run.id,
        runningRunId: run.id,
      }));
    } catch (err) {
      set({ error: errMsg(err) });
    }
  },

  async cancelRun() {
    const { runningRunId } = get();
    if (!runningRunId) return;
    try {
      await tauriClient.arenaCancelRun(runningRunId);
    } catch (err) {
      set({ error: errMsg(err) });
    }
  },

  async setWinner(runId, modelId) {
    try {
      await tauriClient.arenaSetWinner(runId, modelId);
      set((state) => ({
        runs: state.runs.map((r) => (r.id === runId ? { ...r, winnerModelId: modelId } : r)),
      }));
    } catch (err) {
      set({ error: errMsg(err) });
    }
  },

  async deleteRun(runId) {
    try {
      await tauriClient.arenaDeleteRun(runId);
      set((state) => ({
        runs: state.runs.filter((r) => r.id !== runId),
        activeRunId: state.activeRunId === runId ? null : state.activeRunId,
      }));
    } catch (err) {
      set({ error: errMsg(err) });
    }
  },

  async openScorecard(runId) {
    if (!isTauriRuntime()) {
      set({ scorecardOpen: true });
      return;
    }
    set({ error: null });
    try {
      const bundle = await tauriClient.arenaBuildScorecard(runId);
      set({ scorecardBundle: bundle, scorecardOpen: true });
    } catch (err) {
      set({ error: errMsg(err) });
    }
  },

  closeScorecard: () => set({ scorecardOpen: false }),
  clearError: () => set({ error: null }),
}));
