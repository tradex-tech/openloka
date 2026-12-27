import { useTranslation } from "react-i18next";
import { Brush, Crop, Expand, Layers, Maximize2, Scissors } from "lucide-react";
import type { StudioActiveTool } from "./useStudioStore";

interface EditToolbarProps {
  activeTool: StudioActiveTool;
  busy: boolean;
  onSelectTool: (tool: StudioActiveTool) => void;
  onRemoveBackground: () => void;
  onOpenBatch: () => void;
}

export function EditToolbar({
  activeTool,
  busy,
  onSelectTool,
  onRemoveBackground,
  onOpenBatch,
}: EditToolbarProps) {
  const { t } = useTranslation();

  const btnClass = (active: boolean) =>
    `inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium whitespace-nowrap transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed ${
      active
        ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
    }`;

  return (
    <div className="relative z-20 flex shrink-0 items-center justify-center">
      <div className="bento-card flex flex-wrap items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1">
        <button
          type="button"
          aria-pressed={activeTool === "annotate"}
          disabled={busy}
          onClick={() => onSelectTool(activeTool === "annotate" ? "none" : "annotate")}
          className={btnClass(activeTool === "annotate")}
        >
          <Brush className="h-3.5 w-3.5" />
          <span>{t("studio.tools.inpaint")}</span>
        </button>

        <button
          type="button"
          aria-pressed={activeTool === "outpaint"}
          disabled={busy}
          onClick={() => onSelectTool(activeTool === "outpaint" ? "none" : "outpaint")}
          className={btnClass(activeTool === "outpaint")}
        >
          <Expand className="h-3.5 w-3.5" />
          <span>{t("studio.tools.outpaint")}</span>
        </button>

        <button
          type="button"
          aria-pressed={false}
          disabled={busy}
          onClick={onRemoveBackground}
          className={btnClass(false)}
        >
          <Scissors className="h-3.5 w-3.5" />
          <span>{t("studio.tools.bgRemove")}</span>
        </button>

        <button
          type="button"
          aria-pressed={activeTool === "upscale"}
          disabled={busy}
          onClick={() => onSelectTool(activeTool === "upscale" ? "none" : "upscale")}
          className={btnClass(activeTool === "upscale")}
        >
          <Maximize2 className="h-3.5 w-3.5" />
          <span>{t("studio.tools.upscale")}</span>
        </button>

        <button
          type="button"
          aria-pressed={activeTool === "quick_edit"}
          disabled={busy}
          onClick={() => onSelectTool(activeTool === "quick_edit" ? "none" : "quick_edit")}
          className={btnClass(activeTool === "quick_edit")}
        >
          <Crop className="h-3.5 w-3.5" />
          <span>{t("studio.tools.quickEdit")}</span>
        </button>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <button type="button" aria-pressed={false} onClick={onOpenBatch} className={btnClass(false)}>
          <Layers className="h-3.5 w-3.5" />
          <span>{t("studio.tools.batch")}</span>
        </button>
      </div>
    </div>
  );
}
