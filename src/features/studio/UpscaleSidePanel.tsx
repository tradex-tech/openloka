import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Maximize2, ShieldCheck, Sparkles, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import type { FaceRestoreRequest, StudioAsset, UpscalePreset } from "@/core/types/ipc";

type EnhanceTab = "upscale" | "face_restore";

interface UpscaleSidePanelProps {
  asset: StudioAsset;
  busy: boolean;
  onApply: (scale: 2 | 4, preset: UpscalePreset) => void;
  onRestoreFaces: (req: FaceRestoreRequest) => void;
  onClose: () => void;
}

const STRENGTH_PRESETS = [
  { key: "natural", value: 0.65 },
  { key: "standard", value: 0.85 },
  { key: "strong", value: 1.0 },
] as const;

export function UpscaleSidePanel({
  asset,
  busy,
  onApply,
  onRestoreFaces,
  onClose,
}: UpscaleSidePanelProps) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<EnhanceTab>("upscale");
  const [scale, setScale] = useState<2 | 4>(2);
  const [preset, setPreset] = useState<UpscalePreset>("photo");
  const [strength, setStrength] = useState<number>(0.85);
  const [upscaleAfter, setUpscaleAfter] = useState<boolean>(false);

  return (
    <aside className="bento-card flex w-[228px] shrink-0 self-center max-h-full overflow-y-auto flex-col gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="text-xs font-semibold text-[var(--text-primary)]">
          {t("studio.tools.enhanceAndUpscale")}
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

      <SegmentedControl<EnhanceTab>
        value={tab}
        onChange={setTab}
        options={[
          { value: "upscale", label: t("studio.upscale.tabUpscale") },
          { value: "face_restore", label: t("studio.faceRestore.tabLabel") },
        ]}
      />

      {tab === "upscale" ? (
        <>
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
            variant="primary"
            size="sm"
            disabled={busy}
            onClick={() => onApply(scale, preset)}
            className="w-full justify-center"
          >
            <Maximize2 className="h-3.5 w-3.5" />
            <span>{t("studio.upscale.apply")}</span>
          </Button>
        </>
      ) : (
        <>
          <div className="flex items-start gap-1.5 rounded-lg border border-emerald-500/20 bg-emerald-500/8 px-2 py-1.5 text-[10px] leading-snug text-[var(--text-secondary)]">
            <ShieldCheck className="mt-0.5 h-3 w-3 shrink-0 text-[var(--accent-emerald)]" />
            <span>{t("studio.faceRestore.offlineHint")}</span>
          </div>

          <div className="space-y-1.5">
            <span className="text-[11px] font-medium text-[var(--text-muted)]">
              {t("studio.faceRestore.strength")}
            </span>
            <div className="grid grid-cols-3 gap-1">
              {STRENGTH_PRESETS.map((p) => (
                <button
                  key={p.key}
                  type="button"
                  disabled={busy}
                  onClick={() => setStrength(p.value)}
                  className={`rounded-lg border py-1.5 text-[10px] font-medium tabular-nums transition cursor-pointer ${
                    Math.abs(strength - p.value) < 0.01
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]"
                  }`}
                >
                  {t(`studio.faceRestore.${p.key}`)}
                </button>
              ))}
            </div>
          </div>

          <label className="flex items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-[11px] text-[var(--text-secondary)] cursor-pointer">
            <input
              type="checkbox"
              checked={upscaleAfter}
              disabled={busy}
              onChange={(e) => setUpscaleAfter(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            <span>{t("studio.faceRestore.upscaleAfter")}</span>
          </label>

          <Button
            variant="primary"
            size="sm"
            disabled={busy}
            onClick={() =>
              onRestoreFaces({
                assetId: asset.id,
                strength,
                upscaleAfter,
                upscalePreset: upscaleAfter ? "photo" : null,
              })
            }
            className="w-full justify-center"
          >
            <Sparkles className="h-3.5 w-3.5" />
            <span>{t("studio.faceRestore.apply")}</span>
          </Button>

          <p className="text-[10px] leading-relaxed text-[var(--text-muted)]">
            {t("studio.faceRestore.downloadNote")}
          </p>
        </>
      )}
    </aside>
  );
}
