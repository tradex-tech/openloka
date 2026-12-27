import { useTranslation } from "react-i18next";
import { STUDIO_TOOLS, type StudioToolDefinition } from "./studioToolRegistry";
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

  const renderTool = (tool: StudioToolDefinition) => {
    const Icon = tool.icon;
    const isActive = tool.kind === "panel" && activeTool === tool.id;
    const isDisabled = tool.id !== "batch" && busy;
    const onClick = () => {
      if (tool.id === "bg_remove") {
        onRemoveBackground();
      } else if (tool.id === "batch") {
        onOpenBatch();
      } else {
        onSelectTool(activeTool === tool.id ? "none" : tool.id);
      }
    };
    return (
      <button
        key={tool.id}
        type="button"
        aria-pressed={isActive}
        disabled={isDisabled}
        onClick={onClick}
        className={btnClass(isActive)}
      >
        <Icon className="h-3.5 w-3.5" />
        <span>{t(tool.labelKey)}</span>
      </button>
    );
  };

  const primaryTools = STUDIO_TOOLS.filter((tool) => tool.section === "primary");
  const utilityTools = STUDIO_TOOLS.filter((tool) => tool.section === "utility");

  return (
    <div className="relative z-20 flex shrink-0 items-center justify-center">
      <div className="bento-card flex flex-wrap items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1">
        {primaryTools.map(renderTool)}
        {utilityTools.length > 0 && (
          <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />
        )}
        {utilityTools.map(renderTool)}
      </div>
    </div>
  );
}
