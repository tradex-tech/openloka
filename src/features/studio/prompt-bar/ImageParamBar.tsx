import { useTranslation } from "react-i18next";
import {
  Download,
  Loader2,
  Paperclip,
  Plus,
  Send,
  SlidersHorizontal,
  Sparkles,
  Square,
  Upload,
  X,
  Zap,
} from "lucide-react";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { SelectPopover, type SelectPopoverOption } from "@/core/components/SelectPopover";
import type {
  StudioAcceleratorPack,
  StudioAsset,
  StudioModelCapability,
  StudioQualityPreset,
} from "@/core/types/ipc";
import { resolveAssetUrl, type StudioAspectRatio } from "../studioUtils";
import type { StudioPromptSubmitMode } from "../useStudioStore";

const ASPECT_RATIOS: StudioAspectRatio[] = ["1:1", "16:9", "9:16", "4:3", "3:4"];
const DENOISE_PRESETS = [
  { key: "subtle", value: 0.4 },
  { key: "balanced", value: 0.7 },
  { key: "strong", value: 0.85 },
] as const;

export function Img2ImgStrengthStrip({
  activeAsset,
  denoiseStrength,
  busy,
  onSetDenoiseStrength,
}: {
  activeAsset: StudioAsset;
  denoiseStrength: number;
  busy: boolean;
  onSetDenoiseStrength: (v: number) => void;
}) {
  const { t } = useTranslation();
  const nearestDenoise = DENOISE_PRESETS.reduce((best, cur) =>
    Math.abs(cur.value - denoiseStrength) < Math.abs(best.value - denoiseStrength) ? cur : best,
  ).value;
  return (
    <div className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/70 px-2 py-1.5">
      <div className="flex min-w-0 items-center gap-2 text-[11px] text-[var(--text-secondary)]">
        <img
          src={resolveAssetUrl(activeAsset.thumbPath ?? activeAsset.filePath)}
          alt={t("studio.img2imgBar.label")}
          className="h-7 w-7 shrink-0 rounded-lg border border-[var(--border-subtle)] object-cover"
        />
        <span className="truncate font-medium text-[var(--text-primary)]">
          {t("studio.img2imgBar.label")}
        </span>
      </div>
      <div className="flex items-center gap-1 text-[11px]">
        <span className="mr-1 text-[var(--text-muted)]">{t("studio.img2imgBar.strength")}</span>
        {DENOISE_PRESETS.map((p) => (
          <button
            key={p.key}
            type="button"
            disabled={busy}
            onClick={() => onSetDenoiseStrength(p.value)}
            className={`rounded-full border px-2 py-0.5 tabular-nums transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
              nearestDenoise === p.value
                ? "border-[var(--accent)] bg-[var(--accent-soft)] font-medium text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            }`}
          >
            {t(`studio.img2imgBar.${p.key}`)}
          </button>
        ))}
      </div>
    </div>
  );
}

export function ReferenceAssetChip({
  referenceAsset,
  busy,
  onClearReference,
}: {
  referenceAsset: StudioAsset;
  busy: boolean;
  onClearReference: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="mb-2 flex items-center gap-2">
      <div className="inline-flex items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-1 pr-2 text-[11px] text-[var(--text-secondary)]">
        <img
          src={resolveAssetUrl(referenceAsset.thumbPath ?? referenceAsset.filePath)}
          alt={t("studio.refImageChip")}
          className="h-7 w-7 rounded-lg object-cover"
        />
        <span>{t("studio.refImageChip")}</span>
        <button
          type="button"
          disabled={busy}
          onClick={onClearReference}
          className="rounded-full p-0.5 hover:bg-[var(--bg-well)] hover:text-red-500 cursor-pointer"
        >
          <X className="h-3 w-3" />
        </button>
      </div>
    </div>
  );
}

export function ImageParamBar({
  busy,
  enhancingPrompt,
  hasActiveAsset,
  supportsRefAttach,
  hasModels,
  selectedValue,
  selectedModelLabel,
  modelPopoverOptions,
  matchedAccelerator,
  acceleratorActive,
  useAcceleratorLora,
  installingAcceleratorPackId,
  isVideoModel,
  isGenerateMode,
  isT2iImg2ImgMode,
  lockModeToEdit,
  activeCap,
  aspectRatio,
  qualityPreset,
  batchCount,
  paramsOpen,
  canSubmit,
  submitTitle,
  onImportBase,
  onPickReference,
  onOpenImageModels,
  onSelectModelValue,
  onToggleAcceleratorLora,
  onInstallAcceleratorPack,
  onChangePromptMode,
  onChangeAspectRatio,
  onChangeQualityPreset,
  onChangeBatchCount,
  onToggleParams,
  onEnhancePrompt,
  onCancel,
  onPrimarySubmit,
}: {
  busy: boolean;
  enhancingPrompt: boolean;
  hasActiveAsset: boolean;
  supportsRefAttach: boolean;
  hasModels: boolean;
  selectedValue: string;
  selectedModelLabel: string;
  modelPopoverOptions: SelectPopoverOption[];
  matchedAccelerator?: StudioAcceleratorPack;
  acceleratorActive: boolean;
  useAcceleratorLora?: boolean;
  installingAcceleratorPackId?: string | null;
  isVideoModel: boolean;
  isGenerateMode: boolean;
  isT2iImg2ImgMode: boolean;
  lockModeToEdit: boolean;
  activeCap: StudioModelCapability;
  aspectRatio: StudioAspectRatio;
  qualityPreset: StudioQualityPreset;
  batchCount: 1 | 2 | 4;
  paramsOpen: boolean;
  canSubmit: boolean;
  submitTitle: string;
  onImportBase: () => void;
  onPickReference: () => void;
  onOpenImageModels: () => void;
  onSelectModelValue: (val: string) => void;
  onToggleAcceleratorLora?: (enabled: boolean) => void;
  onInstallAcceleratorPack?: (packId: string) => void;
  onChangePromptMode: (mode: StudioPromptSubmitMode) => void;
  onChangeAspectRatio: (r: StudioAspectRatio) => void;
  onChangeQualityPreset: (q: StudioQualityPreset) => void;
  onChangeBatchCount: (c: 1 | 2 | 4) => void;
  onToggleParams: () => void;
  onEnhancePrompt: () => void;
  onCancel: () => void;
  onPrimarySubmit: () => void;
}) {
  const { t } = useTranslation();
  const aspectPopoverOptions = ASPECT_RATIOS.map((r) => ({ value: r, label: r }));
  const qualityPopoverOptions = (["fast", "balanced", "high"] as const).map((q) => ({
    value: q,
    label: t(`studio.quality.${q}`),
    description: t(`studio.qualityDesc.${q}`),
  }));
  const batchPopoverOptions = ([1, 2, 4] as const).map((n) => ({
    value: String(n),
    label: t("studio.batchOption", { count: n }),
  }));

  return (
    <>
      <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
        <div className="flex flex-wrap items-center gap-1 text-xs">
          <button
            type="button"
            disabled={busy}
            onClick={onImportBase}
            className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
          >
            <Upload className="h-3 w-3" />
            <span>{hasActiveAsset ? t("studio.replaceBase") : t("studio.importBase")}</span>
          </button>
          {hasActiveAsset && supportsRefAttach && (
            <button
              type="button"
              disabled={busy}
              onClick={onPickReference}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              <Paperclip className="h-3 w-3" />
              <span>{t("studio.attachRef")}</span>
            </button>
          )}

          {!hasModels ? (
            <button
              type="button"
              disabled={busy}
              onClick={onOpenImageModels}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--accent)]/40 bg-[var(--accent-soft)]/50 px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--accent-soft)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
            >
              <Plus className="h-3 w-3" />
              <span>{t("studio.models.noneInstalledAction")}</span>
            </button>
          ) : (
            <SelectPopover
              value={selectedValue}
              options={modelPopoverOptions}
              placement="top"
              disabled={busy}
              leadingDot
              ariaLabel={t("studio.models.domainImage")}
              triggerLabel={selectedModelLabel}
              triggerClassName={`${
                hasActiveAsset && isGenerateMode ? "max-w-[235px]" : "max-w-[260px]"
              } font-medium`}
              menuWidthClass="w-80"
              onChange={onSelectModelValue}
            />
          )}

          {matchedAccelerator &&
            (matchedAccelerator.installed ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => onToggleAcceleratorLora?.(!useAcceleratorLora)}
                title={t("studio.accelerators.toggleTooltip", {
                  steps: matchedAccelerator.recommendedSteps,
                  cfg: matchedAccelerator.recommendedCfg,
                  hint: matchedAccelerator.speedupHint,
                })}
                className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-1 text-xs font-medium transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
                  acceleratorActive
                    ? "border-[var(--accent)]/50 bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                <Zap className="h-3 w-3 shrink-0" />
                <span>
                  {t("studio.accelerators.pillShort", {
                    steps: matchedAccelerator.recommendedSteps,
                  })}
                </span>
              </button>
            ) : onInstallAcceleratorPack ? (
              <button
                type="button"
                disabled={busy || installingAcceleratorPackId === matchedAccelerator.id}
                onClick={() => onInstallAcceleratorPack(matchedAccelerator.id)}
                title={matchedAccelerator.speedupHint}
                className="inline-flex items-center gap-1 rounded-full border border-dashed border-[var(--accent)]/45 bg-[var(--accent-soft)]/35 px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--accent-soft)]/70 disabled:cursor-not-allowed disabled:opacity-60 cursor-pointer"
              >
                {installingAcceleratorPackId === matchedAccelerator.id ? (
                  <Loader2 className="h-3 w-3 shrink-0 animate-spin" />
                ) : (
                  <>
                    <Zap className="h-3 w-3 shrink-0 text-[var(--accent)]" />
                    <Download className="h-2.5 w-2.5 shrink-0" />
                  </>
                )}
                <span>
                  {t("studio.accelerators.installPill", {
                    steps: matchedAccelerator.recommendedSteps,
                    size: `${Math.round(Number(matchedAccelerator.totalSizeBytes) / (1024 * 1024))} MB`,
                  })}
                </span>
              </button>
            ) : null)}

          {hasActiveAsset && !isVideoModel && (
            <SegmentedControl
              variant="primary"
              size="xs"
              value={isGenerateMode ? "generate" : "edit"}
              onChange={(val) => onChangePromptMode(val)}
              ariaLabel={t("studio.mode.generate")}
              options={[
                {
                  value: "generate",
                  label: t("studio.mode.generate"),
                  disabled: busy || lockModeToEdit,
                },
                {
                  value: "edit",
                  label: activeCap === "t2i" ? t("studio.mode.img2img") : t("studio.mode.edit"),
                  disabled: busy,
                },
              ]}
            />
          )}

          {isGenerateMode && !isVideoModel && (
            <SelectPopover
              value={aspectRatio}
              options={aspectPopoverOptions}
              placement="top"
              disabled={busy}
              ariaLabel={t("studio.aspectRatio")}
              triggerClassName="tabular-nums text-[var(--text-secondary)]"
              menuWidthClass="w-32"
              onChange={(val) => onChangeAspectRatio(val as StudioAspectRatio)}
            />
          )}

          {!isVideoModel && (
            <SelectPopover
              value={qualityPreset}
              options={qualityPopoverOptions}
              placement="top"
              align="right"
              disabled={busy}
              ariaLabel={t("studio.quality.balanced")}
              triggerClassName="text-[var(--text-secondary)]"
              menuWidthClass="w-60"
              onChange={(val) => onChangeQualityPreset(val as StudioQualityPreset)}
            />
          )}

          {isGenerateMode && !isVideoModel && (
            <SelectPopover
              value={String(batchCount)}
              options={batchPopoverOptions}
              placement="top"
              align="right"
              disabled={busy}
              ariaLabel={t("studio.batchOption", { count: batchCount })}
              triggerLabel={String(batchCount)}
              triggerClassName="tabular-nums text-[var(--text-secondary)]"
              menuWidthClass="w-28"
              onChange={(val) => onChangeBatchCount(Number(val) as 1 | 2 | 4)}
            />
          )}

          <button
            type="button"
            disabled={busy}
            onClick={onToggleParams}
            className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-1 transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
              paramsOpen
                ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:bg-[var(--bg-well)]"
            }`}
          >
            <SlidersHorizontal className="h-3 w-3" />
            <span>{t("studio.advancedParams")}</span>
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={enhancingPrompt || busy}
            onClick={onEnhancePrompt}
            className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-xs text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
          >
            <Sparkles
              className={`h-3 w-3 ${enhancingPrompt ? "animate-pulse text-[var(--accent)]" : ""}`}
            />
            <span>{enhancingPrompt ? t("common.loading") : t("studio.enhancePrompt")}</span>
          </button>

          {busy ? (
            <button
              type="button"
              onClick={onCancel}
              aria-label={t("studio.job.cancel")}
              className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-red-500 text-white transition hover:bg-red-600 cursor-pointer"
            >
              <Square className="h-3 w-3 fill-current" />
            </button>
          ) : (
            <button
              type="button"
              disabled={!canSubmit}
              onClick={onPrimarySubmit}
              title={submitTitle}
              aria-label={t("studio.generate")}
              className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-[var(--cta)] text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
            >
              <Send className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>

      {!hasActiveAsset && activeCap === "edit" && hasModels && (
        <p className="mt-2 px-1 text-[11px] text-amber-600 dark:text-amber-400">
          {t("studio.capabilityHint.editNeedsBase")}
        </p>
      )}
      {isT2iImg2ImgMode && !isVideoModel && (
        <p className="mt-2 px-1 text-[11px] text-[var(--text-muted)]">
          {t("studio.capabilityHint.t2iImg2ImgNote")}{" "}
          <button
            type="button"
            onClick={onOpenImageModels}
            className="font-medium text-[var(--accent)] underline underline-offset-2 transition hover:opacity-80 cursor-pointer"
          >
            {t("studio.models.downloadEditCta")}
          </button>
        </p>
      )}
    </>
  );
}
