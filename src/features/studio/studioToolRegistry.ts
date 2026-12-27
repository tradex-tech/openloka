import {
  Brush,
  Crop,
  Expand,
  Layers,
  Maximize2,
  ScanText,
  Scissors,
  Sparkles,
  type LucideIcon,
} from "lucide-react";
import type { StudioActiveTool } from "./useStudioStore";

export type StudioToolActionId = Exclude<StudioActiveTool, "none"> | "batch";

export interface StudioToolDefinition {
  id: StudioToolActionId;
  kind: "panel" | "action";
  renderMode?: "overlay" | "side_panel";
  icon: LucideIcon;
  labelKey: string;
  section: "primary" | "utility";
}

/**
 * Pluggable Studio toolbar & tool registry (mirrors `src/app/navRegistry.ts`).
 * Future v0.2.4 tools (Offline OCR, Face Restore, Text Replace) register here
 * and inside `StudioToolPanelHost.tsx`.
 */
export const STUDIO_TOOLS: ReadonlyArray<StudioToolDefinition> = [
  {
    id: "annotate",
    kind: "panel",
    renderMode: "overlay",
    icon: Brush,
    labelKey: "studio.tools.inpaint",
    section: "primary",
  },
  {
    id: "outpaint",
    kind: "panel",
    renderMode: "overlay",
    icon: Expand,
    labelKey: "studio.tools.outpaint",
    section: "primary",
  },
  {
    id: "cutout",
    kind: "panel",
    renderMode: "side_panel",
    icon: Scissors,
    labelKey: "studio.tools.cutoutAndIdPhoto",
    section: "primary",
  },
  {
    id: "upscale",
    kind: "panel",
    renderMode: "side_panel",
    icon: Maximize2,
    labelKey: "studio.tools.enhanceAndUpscale",
    section: "primary",
  },
  {
    id: "ocr",
    kind: "panel",
    renderMode: "side_panel",
    icon: ScanText,
    labelKey: "studio.tools.ocr",
    section: "primary",
  },
  {
    id: "retouch",
    kind: "panel",
    renderMode: "side_panel",
    icon: Sparkles,
    labelKey: "studio.tools.retouch",
    section: "primary",
  },
  {
    id: "quick_edit",
    kind: "panel",
    renderMode: "side_panel",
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

export function isSidePanelTool(tool: StudioActiveTool): boolean {
  if (tool === "none") return false;
  return STUDIO_TOOLS.some((t) => t.id === tool && t.renderMode === "side_panel");
}
