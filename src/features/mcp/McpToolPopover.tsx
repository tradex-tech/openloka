import { useTranslation } from "react-i18next";
import { Wrench, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import type { McpToolInfo } from "@/core/types/ipc";

interface McpToolPopoverProps {
  open: boolean;
  onClose: () => void;
  tools: McpToolInfo[];
}

export function McpToolPopover({ open, onClose, tools }: McpToolPopoverProps) {
  const { t } = useTranslation();
  if (!open) return null;

  return (
    <div className="bento-card absolute bottom-full left-0 z-30 mb-2 w-80 max-w-[calc(100vw-2rem)] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 shadow-lg">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
          <Wrench className="h-3.5 w-3.5 text-[var(--accent)]" />
          <span>{t("chat.mcpToolsTitle")}</span>
          <Badge>{tools.length}</Badge>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-full p-1 text-[var(--text-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      {tools.length === 0 ? (
        <p className="text-xs leading-relaxed text-[var(--text-muted)]">
          {t("chat.mcpNoToolsHint")}
        </p>
      ) : (
        <div className="max-h-60 space-y-2 overflow-y-auto pr-0.5">
          {tools.map((tool) => (
            <div
              key={tool.qualifiedName}
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 text-xs"
            >
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="font-mono font-semibold text-[var(--text-primary)]">
                  {tool.name}
                </span>
                <Badge>{tool.serverName}</Badge>
              </div>
              {tool.description && (
                <p className="mt-1 line-clamp-2 text-[11px] text-[var(--text-muted)]">
                  {tool.description}
                </p>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
