import type {
  ArenaPromptPreset,
  ArenaRun,
  ArenaRunRequest,
  ArenaScorecardBundle,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

export const arenaClient = {
  arenaGetPresets(): Promise<ArenaPromptPreset[]> {
    return callIpc<ArenaPromptPreset[]>("arena_get_presets");
  },
  arenaStartRun(req: ArenaRunRequest): Promise<ArenaRun> {
    return callIpc<ArenaRun>("arena_start_run", { req });
  },
  arenaCancelRun(runId: string): Promise<void> {
    return callIpc<void>("arena_cancel_run", { runId });
  },
  arenaListRuns(limit = 50): Promise<ArenaRun[]> {
    return callIpc<ArenaRun[]>("arena_list_runs", { limit });
  },
  arenaSetWinner(runId: string, modelId: string | null): Promise<void> {
    return callIpc<void>("arena_set_winner", { runId, modelId });
  },
  arenaDeleteRun(runId: string): Promise<void> {
    return callIpc<void>("arena_delete_run", { runId });
  },
  arenaBuildScorecard(runId: string): Promise<ArenaScorecardBundle> {
    return callIpc<ArenaScorecardBundle>("arena_build_scorecard", { runId });
  },
};
