import { useTranslation } from "react-i18next";
import { ArrowRight, Eraser, History, Palette, Sparkles, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import { RETOUCH_PRESETS, type RetouchPreset } from "./retouchPresets";

interface RetouchPresetsSidePanelProps {
  busy: boolean;
  hasEditModel: boolean;
  onApplyPreset: (preset: RetouchPreset) => void;
  onOpenImageModels: () => void;
  onClose: () => void;
}

const PRESET_ICONS = {
  old_photo_restore: History,
  colorize_bw: Palette,
  remove_watermark: Eraser,
} as const;

export function RetouchPresetsSidePanel({
  busy,
  hasEditModel,
  onApplyPreset,
  onOpenImageModels,
  onClose,
}: RetouchPresetsSidePanelProps) {
  const { t } = useTranslation();

  return (
    <aside className="bento-card flex w-[228px] shrink-0 self-center max-h-full overflow-y-auto flex-col gap-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-xs">
      <div className="flex items-center justify-between">
        <span className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
          <Sparkles className="h-3.5 w-3.5 text-[var(--text-muted)]" />
          <span>{t("studio.tools.retouch")}</span>
        </span>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-full p-1 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      {!hasEditModel ? (
        <div className="space-y-1.5 rounded-xl border border-amber-500/25 bg-amber-500/8 p-2 text-[10px] leading-snug text-[var(--text-secondary)]">
          <p>{t("studio.retouch.needEditModel")}</p>
          <Button
            variant="primary"
            size="sm"
            onClick={onOpenImageModels}
            className="w-full justify-center py-1 text-[11px]"
          >
            <span>{t("studio.retouch.installEditModel")}</span>
            <ArrowRight className="h-3 w-3" />
          </Button>
        </div>
      ) : null}

      <div className="flex flex-col gap-1.5">
        {RETOUCH_PRESETS.map((preset) => {
          const Icon = PRESET_ICONS[preset.id];
          return (
            <button
              key={preset.id}
              type="button"
              disabled={busy || !hasEditModel}
              onClick={() => onApplyPreset(preset)}
              className="flex flex-col items-start gap-0.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-left transition hover:border-[var(--accent)]/60 hover:bg-[var(--bg-muted)]/60 disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              <div className="flex w-full items-center gap-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
                <Icon className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                <span>{t(preset.titleKey)}</span>
              </div>
              <p className="text-[10px] leading-snug text-[var(--text-muted)]">
                {t(preset.descKey)}
              </p>
            </button>
          );
        })}
      </div>

      <p className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 px-2 py-1.5 text-[10px] leading-snug text-[var(--text-muted)]">
        {t("studio.retouch.lamaTip")}
      </p>
    </aside>
  );
}
