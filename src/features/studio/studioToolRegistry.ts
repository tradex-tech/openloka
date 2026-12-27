import {
  Brush,
  Crop,
  Expand,
  Layers,
  Maximize2,
  Scissors,
  type LucideIcon,
} from "lucide-react";
import type { StudioActiveTool } from "./useStudioStore";

export type StudioToolActionId = Exclude<StudioActiveTool, "none"> | "bg_remove" | "batch";

export interface StudioToolDefinition {
  id: StudioToolActionId;
  kind: "panel" | "action";
  icon: LucideIcon;
  labelKey: string;
  section: "primary" | "utility";
}

/**
 * Pluggable Studio toolbar & tool registry (mirrors `src/app/navRegistry.ts`).
 * Future v0.2.4 tools (ID Photo, Offline OCR, Face Restore, Text Replace) register here.
 */
export const STUDIO_TOOLS: ReadonlyArray<StudioToolDefinition> = [
  {
    id: "annotate",
    kind: "panel",
    icon: Brush,
    labelKey: "studio.tools.inpaint",
    section: "primary",
  },
  {
    id: "outpaint",
    kind: "panel",
    icon: Expand,
    labelKey: "studio.tools.outpaint",
    section: "primary",
  },
  {
    id: "bg_remove",
    kind: "action",
    icon: Scissors,
    labelKey: "studio.tools.bgRemove",
    section: "primary",
  },
  {
    id: "upscale",
    kind: "panel",
    icon: Maximize2,
    labelKey: "studio.tools.upscale",
    section: "primary",
  },
  {
    id: "quick_edit",
    kind: "panel",
    icon: Crop,
    labelKey: "studio.tools.quickEdit",
    section: "primary",
  },
  {
    id: "batch",
    kind: "action",
    icon: Layers,
    labelKey: "studio.tools.batch",
    section: "utility",
  },
];
