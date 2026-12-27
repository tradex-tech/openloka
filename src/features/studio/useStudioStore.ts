import { create } from "zustand";
import { createLibrarySlice } from "./store/librarySlice";
import { createParamsSlice } from "./store/paramsSlice";
import type { StudioState } from "./store/types";
import { createWorkspaceSlice } from "./store/workspaceSlice";

export {
  STUDIO_MODEL_PRESETS,
  computeQualityParams,
  isInstructionEditFamily,
} from "./store/presets";
export type {
  ActiveStudioJob,
  StudioActiveTool,
  StudioModelPresetOption,
  StudioPromptSubmitMode,
  StudioState,
  StudioViewMode,
} from "./store/types";

/**
 * Combined Studio Zustand store composed from modular slices:
 * - `store/librarySlice.ts`: collections, sessions, assets, CRUD & filters
 * - `store/paramsSlice.ts`: models, prompts, aspect/quality presets & enhancement
 * - `store/workspaceSlice.ts`: canvas, compare mode, tools, active job & event listeners
 */
export const useStudioStore = create<StudioState>()((...a) => ({
  ...createLibrarySlice(...a),
  ...createParamsSlice(...a),
  ...createWorkspaceSlice(...a),
}));
