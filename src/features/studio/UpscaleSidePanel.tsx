import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Maximize2, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import type { StudioAsset, UpscalePreset } from "@/core/types/ipc";

interface UpscaleSidePanelProps {
  asset: StudioAsset;
  busy: boolean;
  onApply: (scale: 2 | 4, preset: UpscalePreset) => void;
  onClose: () => void;
}

export function UpscaleSidePanel({ asset, busy, onApply, onClose }: UpscaleSidePanelProps) {
  const { t } = useTranslation();
  const [scale, setScale] = useState<2 | 4>(2);
  const [preset, setPreset] = useState<UpscalePreset>("photo");

  return (
    <aside className="bento-card flex w-[228px] shrink-0 self-center max-h-full overflow-y-auto flex-col gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="text-xs font-semibold text-[var(--text-primary)]">
          {t("studio.tools.upscale")}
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

      <div className="space-y-1.5">
        <span className="text-[11px] font-medium text-[var(--text-muted)]">
          {t("studio.upscale.scale")}
        </span>
        <div className="grid grid-cols-2 gap-1.5">
          {([2, 4] as const).map((s) => (
            <button
              key={s}
              type="button"
              disabled={busy}
              onClick={() => setScale(s)}
              className={`rounded-lg border py-1.5 text-xs font-medium tabular-nums transition cursor-pointer ${
                scale === s
                  ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]"
              }`}
            >
              {s}x
            </button>
          ))}
        </div>
      </div>

      <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11px]">
        <div className="text-[var(--text-muted)]">{t("studio.upscale.outputSize")}</div>
        <div className="mt-0.5 font-medium tabular-nums text-[var(--text-primary)]">
          {asset.width * scale} x {asset.height * scale}
        </div>
      </div>

      <div className="space-y-1.5">
        <span className="text-[11px] font-medium text-[var(--text-muted)]">
          {t("studio.upscale.preset")}
        </span>
        <div className="grid grid-cols-3 gap-1">
          {(["photo", "anime", "fast"] as const).map((p) => (
            <button
              key={p}
              type="button"
              disabled={busy}
              onClick={() => setPreset(p)}
              className={`rounded-lg border py-1.5 text-[11px] font-medium transition cursor-pointer ${
                preset === p
                  ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]"
              }`}
            >
              {t(`studio.upscale.${p}`)}
            </button>
          ))}
        </div>
      </div>

      <Button
        size="sm"
        disabled={busy}
        onClick={() => onApply(scale, preset)}
        className="w-full justify-center"
      >
        <Maximize2 className="h-3.5 w-3.5" />
        <span>{t("studio.upscale.apply")}</span>
      </Button>
    </aside>
  );
}
