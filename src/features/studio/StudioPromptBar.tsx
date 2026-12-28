import { useEffect, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Download, Film, Loader2, Paperclip, Plus, Send, SlidersHorizontal, Sparkles, Square, Upload, Wand2, X, Zap } from "lucide-react";
import { Modal } from "@/core/components/Modal";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { SelectPopover } from "@/core/components/SelectPopover";
import type { StudioAcceleratorPack, StudioAsset, StudioModelRecord, StudioQualityPreset } from "@/core/types/ipc";
import { getStudioModelCapability } from "@/features/models/studioCapability";
import { findAcceleratorPackForFamily } from "./acceleratorMatch";
import { buildSeamlessTextReplacePrompt } from "./retouchPresets";
import { resolveAssetUrl, type StudioAspectRatio } from "./studioUtils";
import { StudioParamsPopover } from "./StudioParamsPopover";
import type { StudioPromptSubmitMode } from "./useStudioStore";

interface StudioPromptBarProps {
  prompt: string;
  negativePrompt: string;
  aspectRatio: StudioAspectRatio;
  qualityPreset: StudioQualityPreset;
  batchCount: 1 | 2 | 4;
  selectedModelFamily: string;
  installedModels: StudioModelRecord[];
  acceleratorPacks?: StudioAcceleratorPack[];
  useAcceleratorLora?: boolean;
  installingAcceleratorPackId?: string | null;
  onToggleAcceleratorLora?: (enabled: boolean) => void;
  onInstallAcceleratorPack?: (packId: string) => void;
  promptMode: StudioPromptSubmitMode;
  enhancingPrompt: boolean;
  width: number;
  height: number;
  lockAspect: boolean;
  steps: number;
  cfgScale: number;
  sampler: string;
  seed: number | null;
  seedLocked: boolean;
  denoiseStrength: number;
  inpaintDenoiseStrength: number;
  featherPx: number;
  activeAsset: StudioAsset | null;
  referenceAsset: StudioAsset | null;
  hasActiveAsset: boolean;
  isAnnotating: boolean;
  isOutpainting: boolean;
  hasMask: boolean;
  busy: boolean;
  onChangePrompt: (v: string) => void;
  onChangeNegativePrompt: (v: string) => void;
  onChangeAspectRatio: (r: StudioAspectRatio) => void;
  onChangeQualityPreset: (q: StudioQualityPreset) => void;
  onChangeBatchCount: (c: 1 | 2 | 4) => void;
  onChangePromptMode: (mode: StudioPromptSubmitMode) => void;
  onSelectModelFamily: (family: string) => void;
  onSetDimensions: (w: number, h: number) => void;
  onSetLockAspect: (lock: boolean) => void;
  onSetSteps: (steps: number) => void;
  onSetCfgScale: (cfg: number) => void;
  onSetSampler: (sampler: string) => void;
  onSetSeed: (seed: number | null) => void;
  onSetSeedLocked: (locked: boolean) => void;
  onSetDenoiseStrength: (v: number) => void;
  onSetInpaintDenoiseStrength: (v: number) => void;
  onSetFeatherPx: (px: number) => void;
  onResetDefaults: () => void;
  onPickReference: () => void;
  onClearReference: () => void;
  onImportBase: () => void;
  onOpenImageModels: () => void;
  onEnhancePrompt: () => void;
  onEraseObject: () => void;
  onSubmit: (promptOverride?: string) => void;
  onSubmitVideo?: (params: {
    modelId: string;
    sourceAssetId?: string | null;
    width: number;
    height: number;
    frames: number;
    fps: number;
    interpolateFactor?: 1 | 2 | 3;
  }) => void;
  onCancel: () => void;
}

const ASPECT_RATIOS: StudioAspectRatio[] = ["1:1", "16:9", "9:16", "4:3", "3:4"];

export function StudioPromptBar(props: StudioPromptBarProps) {
  const { t } = useTranslation();
  const [paramsOpen, setParamsOpen] = useState(false);
  const [annotateMode, setAnnotateMode] = useState<"inpaint" | "text_replace">("inpaint");
  const [replacementText, setReplacementText] = useState("");
  const [preserveTextStyle, setPreserveTextStyle] = useState(true);
  const [videoRes, setVideoRes] = useState<"480p" | "720p">("480p");
  const [videoDurationSec, setVideoDurationSec] = useState<2 | 4 | 5>(2);
  const [videoFps, setVideoFps] = useState<16 | 24>(16);
  const [videoRife, setVideoRife] = useState<1 | 2 | 3>(1);
  const [confirmVideoWarn, setConfirmVideoWarn] = useState(false);

  useEffect(() => {
    if (props.busy) setParamsOpen(false);
  }, [props.busy]);

  useEffect(() => {
    if (!props.isAnnotating) {
      setAnnotateMode("inpaint");
      setReplacementText("");
    }
  }, [props.isAnnotating]);

  const usableModels = props.installedModels.filter(
    (m) => m.role === "t2i" || m.role === "edit" || m.role === "inpaint" || m.role === "video",
  );
  const modelOptions = usableModels.length > 0 ? usableModels : props.installedModels;
  const matchedModel = modelOptions.find(
    (m) => m.family === props.selectedModelFamily || m.id === props.selectedModelFamily,
  );
  const isVideoModel = matchedModel?.role === "video";
  const selectedValue = matchedModel?.family ?? modelOptions[0]?.family ?? "";
  const matchedAccelerator =
    matchedModel && props.acceleratorPacks
      ? findAcceleratorPackForFamily(props.acceleratorPacks, matchedModel.family)
      : undefined;
  const acceleratorActive = Boolean(matchedAccelerator?.installed && props.useAcceleratorLora);
  const activeCap = matchedModel
    ? getStudioModelCapability(matchedModel.family, matchedModel.role)
    : "t2i";
  const supportsRefAttach = activeCap === "edit" || activeCap === "hybrid";
  const isGenerateMode = !props.hasActiveAsset || (props.promptMode === "generate" && !props.isAnnotating && !props.isOutpainting);
  const lockModeToEdit = props.isAnnotating || props.isOutpainting;
  const isT2iImg2ImgMode =
    props.hasActiveAsset &&
    !isGenerateMode &&
    activeCap === "t2i" &&
    !props.isAnnotating &&
    !props.isOutpainting;

  const placeholder = props.isOutpainting
    ? t("studio.promptPlaceholderOutpaint")
    : props.isAnnotating
      ? t("studio.promptPlaceholderMask")
      : isT2iImg2ImgMode
        ? t("studio.promptPlaceholderImg2Img")
        : props.hasActiveAsset && props.promptMode === "edit"
          ? t("studio.promptPlaceholderEdit")
          : t("studio.promptPlaceholder");

  const modelPopoverOptions = [
    ...modelOptions.map((m) => {
      if (m.role === "video") {
        return {
          value: m.family,
          label: m.displayName,
          badge: t("studio.ops.video"),
          description: t("studio.video.modelHint"),
        };
      }
      const cap = getStudioModelCapability(m.family, m.role);
      return {
        value: m.family,
        label: m.displayName,
        badge: t(`studio.capability.${cap}`),
        description: t(`studio.capabilityHelp.${cap}`),
      };
    }),
    {
      value: "__download__",
      label: `+ ${t("studio.models.downloadMoreShort")}`,
      dividerBefore: true,
    },
  ];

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

  const denoisePresets = [
    { key: "subtle", value: 0.4 },
    { key: "balanced", value: 0.7 },
    { key: "strong", value: 0.85 },
  ] as const;
  const nearestDenoise = denoisePresets.reduce((best, cur) =>
    Math.abs(cur.value - props.denoiseStrength) < Math.abs(best.value - props.denoiseStrength)
      ? cur
      : best,
  ).value;

  const isTextReplaceMode = props.isAnnotating && annotateMode === "text_replace";
  const triggerVideoSubmit = () => {
    if (!matchedModel || !props.onSubmitVideo) {
      props.onSubmit();
      return;
    }
    const width = videoRes === "720p" ? 1280 : 832;
    const height = videoRes === "720p" ? 720 : 480;
    const rawFrames = videoDurationSec * videoFps + 1;
    // Wan/LTX expect 4k+1 frames.
    const frames = Math.max(5, Math.round((rawFrames - 1) / 4) * 4 + 1);
    const sourceAssetId =
      props.activeAsset && props.activeAsset.mediaType === "image"
        ? props.activeAsset.id
        : null;
    props.onSubmitVideo({
      modelId: matchedModel.id,
      sourceAssetId,
      width,
      height,
      frames,
      fps: videoFps,
      interpolateFactor: videoRife > 1 ? videoRife : undefined,
    });
  };

  const handlePrimarySubmit = () => {
    if (isVideoModel) {
      triggerVideoSubmit();
      return;
    }
    props.onSubmit();
  };

  const builtTextReplacePrompt = buildSeamlessTextReplacePrompt(
    replacementText,
    preserveTextStyle,
  );
  const canSubmit = props.isOutpainting
    ? true
    : isTextReplaceMode
      ? props.hasMask && Boolean(builtTextReplacePrompt) && activeCap !== "t2i"
      : props.isAnnotating
        ? props.hasMask && Boolean(props.prompt.trim())
        : Boolean(props.prompt.trim());

  const handleSubmitEffective = () => {
    if (isTextReplaceMode) {
      if (!builtTextReplacePrompt || !props.hasMask || activeCap === "t2i") return;
      props.onSubmit(builtTextReplacePrompt);
      return;
    }
    props.onSubmit();
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (props.busy || !canSubmit) return;
      handleSubmitEffective();
    }
  };

  const inpaintStrengthPresets = [
    { key: "std", value: 0.85 },
    { key: "strong", value: 0.9 },
    { key: "full", value: 0.95 },
  ] as const;
  const nearestInpaintStrength = inpaintStrengthPresets.reduce((best, cur) =>
    Math.abs(cur.value - props.inpaintDenoiseStrength) <
    Math.abs(best.value - props.inpaintDenoiseStrength)
      ? cur
      : best,
  ).value;

  return (
    <div className="shrink-0 px-5 pb-4 pt-1 lg:px-7">
      <div className="relative mx-auto max-w-5xl">
        <StudioParamsPopover
          open={paramsOpen}
          onClose={() => setParamsOpen(false)}
          selectedModelFamily={props.selectedModelFamily}
          width={props.width}
          height={props.height}
          lockAspect={props.lockAspect}
          steps={props.steps}
          cfgScale={props.cfgScale}
          sampler={props.sampler}
          seed={props.seed}
          seedLocked={props.seedLocked}
          negativePrompt={props.negativePrompt}
          denoiseStrength={
            props.isAnnotating ? props.inpaintDenoiseStrength : props.denoiseStrength
          }
          featherPx={props.featherPx}
          hasActiveAsset={props.hasActiveAsset}
          isAnnotating={props.isAnnotating}
          onSetDimensions={props.onSetDimensions}
          onSetLockAspect={props.onSetLockAspect}
          onSetSteps={props.onSetSteps}
          onSetCfgScale={props.onSetCfgScale}
          onSetSampler={props.onSetSampler}
          onSetSeed={props.onSetSeed}
          onSetSeedLocked={props.onSetSeedLocked}
          onSetNegativePrompt={props.onChangeNegativePrompt}
          onSetDenoiseStrength={
            props.isAnnotating ? props.onSetInpaintDenoiseStrength : props.onSetDenoiseStrength
          }
          onSetFeatherPx={props.onSetFeatherPx}
          onResetDefaults={props.onResetDefaults}
        />

        {props.isAnnotating ? (
          <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
            {/* Compact mask readiness, mode switch & local strength row */}
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2.5 text-[11px]">
                <SegmentedControl<"inpaint" | "text_replace">
                  value={annotateMode}
                  onChange={setAnnotateMode}
                  options={[
                    { value: "inpaint", label: t("studio.annotateBar.modeInpaint") },
                    { value: "text_replace", label: t("studio.textReplace.modeTab") },
                  ]}
                />
                <span
                  className={`h-2 w-2 rounded-full ${
                    props.hasMask ? "bg-emerald-500" : "bg-[var(--text-muted)]/60"
                  }`}
                />
                <span
                  className={
                    props.hasMask
                      ? "font-medium text-[var(--text-primary)]"
                      : "text-[var(--text-muted)]"
                  }
                >
                  {props.hasMask
                    ? t("studio.annotateBar.maskReady")
                    : t("studio.annotateBar.paintFirst")}
                </span>
              </div>
              {!isTextReplaceMode && (
                <div className="flex items-center gap-1 text-[11px]">
                  <span className="mr-1 text-[var(--text-muted)]">
                    {t("studio.annotateBar.strength")}
                  </span>
                  {inpaintStrengthPresets.map((p) => (
                    <button
                      key={p.key}
                      type="button"
                      disabled={props.busy}
                      onClick={() => props.onSetInpaintDenoiseStrength(p.value)}
                      className={`rounded-full border px-2 py-0.5 tabular-nums transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
                        nearestInpaintStrength === p.value
                          ? "border-[var(--accent)] bg-[var(--accent-soft)] font-medium text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      {t(`studio.annotateBar.${p.key}`)}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {isTextReplaceMode ? (
              <div className="space-y-1.5 px-1 py-0.5">
                <input
                  type="text"
                  value={replacementText}
                  disabled={props.busy}
                  onChange={(e) => setReplacementText(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      if (!props.busy && canSubmit) handleSubmitEffective();
                    }
                  }}
                  placeholder={t("studio.textReplace.placeholder")}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none disabled:opacity-60"
                />
                <label className="inline-flex items-center gap-2 text-[11px] text-[var(--text-secondary)] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={preserveTextStyle}
                    disabled={props.busy}
                    onChange={(e) => setPreserveTextStyle(e.target.checked)}
                    className="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  <span>{t("studio.textReplace.preserveStyle")}</span>
                </label>
              </div>
            ) : (
              <textarea
                rows={2}
                value={props.prompt}
                disabled={props.busy}
                onChange={(e) => props.onChangePrompt(e.target.value)}
                onKeyDown={handleKeyDown}
                placeholder={t("studio.annotateBar.placeholder")}
                className="w-full resize-none bg-transparent px-1 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
              />
            )}

            <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={!props.hasMask || props.busy}
                  onClick={props.onEraseObject}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--accent)]/50 bg-[var(--accent-soft)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--accent)] hover:text-white disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
                >
                  <Wand2 className="h-3.5 w-3.5" />
                  <span>{t("studio.annotateBar.eraseAction")}</span>
                </button>
              </div>

              <div className="flex flex-wrap items-center gap-1.5">
                {modelOptions.length > 0 && (
                  <SelectPopover
                    value={selectedValue}
                    options={modelPopoverOptions}
                    placement="top"
                    align="right"
                    disabled={props.busy}
                    leadingDot
                    ariaLabel={t("studio.models.domainImage")}
                    triggerLabel={matchedModel?.displayName ?? modelOptions[0]?.displayName ?? ""}
                    triggerClassName="max-w-[260px] font-medium"
                    menuWidthClass="w-80"
                    onChange={(val) => {
                      if (val === "__download__") {
                        props.onOpenImageModels();
                        return;
                      }
                      props.onSelectModelFamily(val);
                    }}
                  />
                )}

                <button
                  type="button"
                  disabled={props.busy}
                  onClick={() => setParamsOpen((v) => !v)}
                  className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-1 text-xs transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
                    paramsOpen
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:bg-[var(--bg-well)]"
                  }`}
                >
                  <SlidersHorizontal className="h-3 w-3" />
                  <span>{t("studio.advancedParams")}</span>
                </button>

                {props.busy ? (
                  <button
                    type="button"
                    onClick={props.onCancel}
                    aria-label={t("studio.job.cancel")}
                    className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-red-500 text-white transition hover:bg-red-600 cursor-pointer"
                  >
                    <Square className="h-3 w-3 fill-current" />
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!canSubmit || props.busy}
                    onClick={handleSubmitEffective}
                    className="inline-flex items-center gap-1.5 rounded-full bg-[var(--cta)] px-3.5 py-1.5 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
                  >
                    <Send className="h-3.5 w-3.5" />
                    <span>
                      {isTextReplaceMode
                        ? t("studio.textReplace.applyAction")
                        : t("studio.annotateBar.inpaintAction")}
                    </span>
                  </button>
                )}
              </div>
            </div>

            {activeCap === "t2i" && modelOptions.length > 0 && (
              <p className="mt-2 px-1 text-[11px] text-[var(--text-muted)]">
                {t("studio.annotateBar.t2iNote")}{" "}
                <button
                  type="button"
                  onClick={props.onOpenImageModels}
                  className="font-medium text-[var(--accent)] underline underline-offset-2 transition hover:opacity-80 cursor-pointer"
                >
                  {t("studio.models.downloadEditCta")}
                </button>
              </p>
            )}
          </div>
        ) : (
        <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
          {/* Compact video controls when a video model is active */}
          {isVideoModel && (
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 px-2.5 py-1.5 text-[11px]">
              <div className="flex items-center gap-2 text-[var(--text-secondary)]">
                <Film className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span className="font-medium text-[var(--text-primary)]">
                  {props.activeAsset?.mediaType === "image"
                    ? t("studio.video.modeI2v")
                    : t("studio.video.modeT2v")}
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <SegmentedControl<"480p" | "720p">
                  size="xs"
                  value={videoRes}
                  onChange={setVideoRes}
                  ariaLabel={t("studio.video.resolution")}
                  options={[
                    { value: "480p", label: "480p" },
                    { value: "720p", label: "720p" },
                  ]}
                />
                <SegmentedControl<string>
                  size="xs"
                  value={String(videoDurationSec)}
                  onChange={(v) => setVideoDurationSec(Number(v) as 2 | 4 | 5)}
                  ariaLabel={t("studio.video.duration")}
                  options={[
                    { value: "2", label: "2s" },
                    { value: "4", label: "4s" },
                    { value: "5", label: "5s" },
                  ]}
                />
                <SegmentedControl<string>
                  size="xs"
                  value={String(videoFps)}
                  onChange={(v) => setVideoFps(Number(v) as 16 | 24)}
                  ariaLabel="FPS"
                  options={[
                    { value: "16", label: "16 fps" },
                    { value: "24", label: "24 fps" },
                  ]}
                />
                <span title={t("studio.video.rifeHint")} className="inline-flex">
                  <SegmentedControl<string>
                    size="xs"
                    value={String(videoRife)}
                    onChange={(v) => setVideoRife(Number(v) as 1 | 2 | 3)}
                    ariaLabel={t("studio.video.rifeLabel")}
                    options={[
                      { value: "1", label: t("studio.video.rifeOff") },
                      { value: "2", label: t("studio.video.rife2x") },
                      { value: "3", label: t("studio.video.rife3x") },
                    ]}
                  />
                </span>
              </div>
            </div>
          )}

          {/* Compact Img2Img base indicator & quick denoise selector when restyling with pure T2I */}
          {isT2iImg2ImgMode && props.activeAsset && (
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/70 px-2 py-1.5">
              <div className="flex min-w-0 items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                <img
                  src={resolveAssetUrl(props.activeAsset.thumbPath ?? props.activeAsset.filePath)}
                  alt={t("studio.img2imgBar.label")}
                  className="h-7 w-7 shrink-0 rounded-lg border border-[var(--border-subtle)] object-cover"
                />
                <span className="truncate font-medium text-[var(--text-primary)]">
                  {t("studio.img2imgBar.label")}
                </span>
              </div>
              <div className="flex items-center gap-1 text-[11px]">
                <span className="mr-1 text-[var(--text-muted)]">
                  {t("studio.img2imgBar.strength")}
                </span>
                {denoisePresets.map((p) => (
                  <button
                    key={p.key}
                    type="button"
                    disabled={props.busy}
                    onClick={() => props.onSetDenoiseStrength(p.value)}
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
          )}

          {/* Optional attached secondary reference image chip (edit/hybrid models only) */}
          {props.referenceAsset && supportsRefAttach && (
            <div className="mb-2 flex items-center gap-2">
              <div className="inline-flex items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-1 pr-2 text-[11px] text-[var(--text-secondary)]">
                <img
                  src={resolveAssetUrl(props.referenceAsset.thumbPath ?? props.referenceAsset.filePath)}
                  alt={t("studio.refImageChip")}
                  className="h-7 w-7 rounded-lg object-cover"
                />
                <span>{t("studio.refImageChip")}</span>
                <button
                  type="button"
                  disabled={props.busy}
                  onClick={props.onClearReference}
                  className="rounded-full p-0.5 hover:bg-[var(--bg-well)] hover:text-red-500 cursor-pointer"
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            </div>
          )}

          <textarea
            rows={2}
            value={props.prompt}
            disabled={props.busy}
            onChange={(e) => props.onChangePrompt(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={placeholder}
            className="w-full resize-none bg-transparent px-1 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
          />
          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
            <div className="flex flex-wrap items-center gap-1 text-xs">
              <button
                type="button"
                disabled={props.busy}
                onClick={props.onImportBase}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
              >
                <Upload className="h-3 w-3" />
                <span>{props.hasActiveAsset ? t("studio.replaceBase") : t("studio.importBase")}</span>
              </button>
              {props.hasActiveAsset && supportsRefAttach && (
                <button
                  type="button"
                  disabled={props.busy}
                  onClick={props.onPickReference}
                  className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
                >
                  <Paperclip className="h-3 w-3" />
                  <span>{t("studio.attachRef")}</span>
                </button>
              )}

              {/* Installed-only model selector with Bento popover */}
              {modelOptions.length === 0 ? (
                <button
                  type="button"
                  disabled={props.busy}
                  onClick={props.onOpenImageModels}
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
                  disabled={props.busy}
                  leadingDot
                  ariaLabel={t("studio.models.domainImage")}
                  triggerLabel={matchedModel?.displayName ?? modelOptions[0]?.displayName ?? ""}
                  triggerClassName={`${
                    props.hasActiveAsset && isGenerateMode ? "max-w-[235px]" : "max-w-[260px]"
                  } font-medium`}
                  menuWidthClass="w-80"
                  onChange={(val) => {
                    if (val === "__download__") {
                      props.onOpenImageModels();
                      return;
                    }
                    props.onSelectModelFamily(val);
                  }}
                />
              )}

              {/* Curated 4-step Lightning LoRA toggle / 1-click install pill */}
              {matchedAccelerator && (
                matchedAccelerator.installed ? (
                  <button
                    type="button"
                    disabled={props.busy}
                    onClick={() => props.onToggleAcceleratorLora?.(!props.useAcceleratorLora)}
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
                ) : props.onInstallAcceleratorPack ? (
                  <button
                    type="button"
                    disabled={props.busy || props.installingAcceleratorPackId === matchedAccelerator.id}
                    onClick={() => props.onInstallAcceleratorPack?.(matchedAccelerator.id)}
                    title={matchedAccelerator.speedupHint}
                    className="inline-flex items-center gap-1 rounded-full border border-dashed border-[var(--accent)]/45 bg-[var(--accent-soft)]/35 px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] transition hover:bg-[var(--accent-soft)]/70 disabled:cursor-not-allowed disabled:opacity-60 cursor-pointer"
                  >
                    {props.installingAcceleratorPackId === matchedAccelerator.id ? (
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
                ) : null
              )}

              {/* Explicit Generate vs Edit / Img2Img toggle when an image is open on canvas */}
              {props.hasActiveAsset && !isVideoModel && (
                <SegmentedControl
                  variant="primary"
                  size="xs"
                  value={isGenerateMode ? "generate" : "edit"}
                  onChange={(val) => props.onChangePromptMode(val)}
                  ariaLabel={t("studio.mode.generate")}
                  options={[
                    {
                      value: "generate",
                      label: t("studio.mode.generate"),
                      disabled: props.busy || lockModeToEdit,
                    },
                    {
                      value: "edit",
                      label: activeCap === "t2i" ? t("studio.mode.img2img") : t("studio.mode.edit"),
                      disabled: props.busy,
                    },
                  ]}
                />
              )}

              {isGenerateMode && !isVideoModel && (
                <SelectPopover
                  value={props.aspectRatio}
                  options={aspectPopoverOptions}
                  placement="top"
                  disabled={props.busy}
                  ariaLabel={t("studio.aspectRatio")}
                  triggerClassName="tabular-nums text-[var(--text-secondary)]"
                  menuWidthClass="w-32"
                  onChange={(val) => props.onChangeAspectRatio(val as StudioAspectRatio)}
                />
              )}

              {!isVideoModel && (
                <SelectPopover
                  value={props.qualityPreset}
                  options={qualityPopoverOptions}
                  placement="top"
                  align="right"
                  disabled={props.busy}
                  ariaLabel={t("studio.quality.balanced")}
                  triggerClassName="text-[var(--text-secondary)]"
                  menuWidthClass="w-60"
                  onChange={(val) => props.onChangeQualityPreset(val as StudioQualityPreset)}
                />
              )}

              {isGenerateMode && !isVideoModel && (
                <SelectPopover
                  value={String(props.batchCount)}
                  options={batchPopoverOptions}
                  placement="top"
                  align="right"
                  disabled={props.busy}
                  ariaLabel={t("studio.batchOption", { count: props.batchCount })}
                  triggerLabel={String(props.batchCount)}
                  triggerClassName="tabular-nums text-[var(--text-secondary)]"
                  menuWidthClass="w-28"
                  onChange={(val) => props.onChangeBatchCount(Number(val) as 1 | 2 | 4)}
                />
              )}

              <button
                type="button"
                disabled={props.busy}
                onClick={() => setParamsOpen((v) => !v)}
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
                disabled={props.enhancingPrompt || props.busy}
                onClick={props.onEnhancePrompt}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-xs text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
              >
                <Sparkles
                  className={`h-3 w-3 ${props.enhancingPrompt ? "animate-pulse text-[var(--accent)]" : ""}`}
                />
                <span>
                  {props.enhancingPrompt ? t("common.loading") : t("studio.enhancePrompt")}
                </span>
              </button>

              {props.busy ? (
                <button
                  type="button"
                  onClick={props.onCancel}
                  aria-label={t("studio.job.cancel")}
                  className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-red-500 text-white transition hover:bg-red-600 cursor-pointer"
                >
                  <Square className="h-3 w-3 fill-current" />
                </button>
              ) : (
                <button
                  type="button"
                  disabled={!canSubmit}
                  onClick={handlePrimarySubmit}
                  title={
                    isVideoModel
                      ? t("studio.ops.video")
                      : props.isAnnotating && props.hasMask && !props.prompt.trim()
                        ? t("studio.mask.quickErase")
                        : t("studio.generate")
                  }
                  aria-label={t("studio.generate")}
                  className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-[var(--cta)] text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
                >
                  <Send className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>

          {/* Honest capability guidance hints */}
          {!props.hasActiveAsset && activeCap === "edit" && modelOptions.length > 0 && (
            <p className="mt-2 px-1 text-[11px] text-amber-600 dark:text-amber-400">
              {t("studio.capabilityHint.editNeedsBase")}
            </p>
          )}
          {isT2iImg2ImgMode && !isVideoModel && (
            <p className="mt-2 px-1 text-[11px] text-[var(--text-muted)]">
              {t("studio.capabilityHint.t2iImg2ImgNote")}{" "}
              <button
                type="button"
                onClick={props.onOpenImageModels}
                className="font-medium text-[var(--accent)] underline underline-offset-2 transition hover:opacity-80 cursor-pointer"
              >
                {t("studio.models.downloadEditCta")}
              </button>
            </p>
          )}
        </div>
        )}
      </div>

      <Modal
        open={confirmVideoWarn}
        title={t("studio.video.warnTitle")}
        onClose={() => setConfirmVideoWarn(false)}
        closeLabel={t("common.close")}
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--text-secondary)]">
            {t("studio.video.warnBody")}
          </p>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setConfirmVideoWarn(false)}
              className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] cursor-pointer"
            >
              {t("common.cancel")}
            </button>
            <button
              type="button"
              onClick={() => {
                setConfirmVideoWarn(false);
                triggerVideoSubmit();
              }}
              className="rounded-lg bg-[var(--cta)] px-3 py-1.5 text-xs font-medium text-[var(--on-cta)] cursor-pointer"
            >
              {t("studio.video.warnProceed")}
            </button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
