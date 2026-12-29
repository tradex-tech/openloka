import { useEffect, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import type {
  StudioAcceleratorPack,
  StudioAsset,
  StudioModelRecord,
  StudioQualityPreset,
} from "@/core/types/ipc";
import { getStudioModelCapability } from "@/features/models/studioCapability";
import { findAcceleratorPackForFamily } from "./acceleratorMatch";
import {
  ImageParamBar,
  Img2ImgStrengthStrip,
  ReferenceAssetChip,
} from "./prompt-bar/ImageParamBar";
import { AnnotatePromptCard, MainPromptTextarea } from "./prompt-bar/PromptTextarea";
import {
  computeVideoDimensionsAndFrames,
  type StudioVideoDurationSec,
  type StudioVideoFps,
  type StudioVideoRes,
  type StudioVideoRife,
  VideoParamBar,
  VideoWarningModal,
} from "./prompt-bar/VideoParamBar";
import { buildSeamlessTextReplacePrompt } from "./retouchPresets";
import { type StudioAspectRatio } from "./studioUtils";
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

export function StudioPromptBar(props: StudioPromptBarProps) {
  const { t } = useTranslation();
  const [paramsOpen, setParamsOpen] = useState(false);
  const [annotateMode, setAnnotateMode] = useState<"inpaint" | "text_replace">("inpaint");
  const [replacementText, setReplacementText] = useState("");
  const [preserveTextStyle, setPreserveTextStyle] = useState(true);
  const [videoRes, setVideoRes] = useState<StudioVideoRes>("480p");
  const [videoDurationSec, setVideoDurationSec] = useState<StudioVideoDurationSec>(2);
  const [videoFps, setVideoFps] = useState<StudioVideoFps>(16);
  const [videoRife, setVideoRife] = useState<StudioVideoRife>(1);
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
  const selectedModelLabel = matchedModel?.displayName ?? modelOptions[0]?.displayName ?? "";
  const matchedAccelerator =
    matchedModel && props.acceleratorPacks
      ? findAcceleratorPackForFamily(props.acceleratorPacks, matchedModel.family)
      : undefined;
  const acceleratorActive = Boolean(matchedAccelerator?.installed && props.useAcceleratorLora);
  const activeCap = matchedModel
    ? getStudioModelCapability(matchedModel.family, matchedModel.role)
    : "t2i";
  const supportsRefAttach = activeCap === "edit" || activeCap === "hybrid";
  const isGenerateMode =
    !props.hasActiveAsset ||
    (props.promptMode === "generate" && !props.isAnnotating && !props.isOutpainting);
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

  const handleSelectModelValue = (val: string) => {
    if (val === "__download__") {
      props.onOpenImageModels();
      return;
    }
    props.onSelectModelFamily(val);
  };

  const triggerVideoSubmit = () => {
    if (!matchedModel || !props.onSubmitVideo) {
      props.onSubmit();
      return;
    }
    const { width, height, frames } = computeVideoDimensionsAndFrames(
      videoRes,
      videoDurationSec,
      videoFps,
    );
    const sourceAssetId =
      props.activeAsset && props.activeAsset.mediaType === "image" ? props.activeAsset.id : null;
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

  const isTextReplaceMode = props.isAnnotating && annotateMode === "text_replace";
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
      if (isVideoModel && !props.isAnnotating) {
        triggerVideoSubmit();
        return;
      }
      handleSubmitEffective();
    }
  };

  const submitTitle = isVideoModel
    ? t("studio.ops.video")
    : props.isAnnotating && props.hasMask && !props.prompt.trim()
      ? t("studio.mask.quickErase")
      : t("studio.generate");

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
          <AnnotatePromptCard
            prompt={props.prompt}
            busy={props.busy}
            hasMask={props.hasMask}
            annotateMode={annotateMode}
            replacementText={replacementText}
            preserveTextStyle={preserveTextStyle}
            inpaintDenoiseStrength={props.inpaintDenoiseStrength}
            paramsOpen={paramsOpen}
            canSubmit={canSubmit}
            activeCap={activeCap}
            hasModels={modelOptions.length > 0}
            selectedValue={selectedValue}
            selectedModelLabel={selectedModelLabel}
            modelPopoverOptions={modelPopoverOptions}
            onChangeAnnotateMode={setAnnotateMode}
            onChangeReplacementText={setReplacementText}
            onChangePreserveTextStyle={setPreserveTextStyle}
            onChangePrompt={props.onChangePrompt}
            onKeyDown={handleKeyDown}
            onSetInpaintDenoiseStrength={props.onSetInpaintDenoiseStrength}
            onEraseObject={props.onEraseObject}
            onSelectModelValue={handleSelectModelValue}
            onOpenImageModels={props.onOpenImageModels}
            onToggleParams={() => setParamsOpen((v) => !v)}
            onCancel={props.onCancel}
            onSubmitEffective={handleSubmitEffective}
          />
        ) : (
          <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
            {isVideoModel && (
              <VideoParamBar
                isImageToVideo={props.activeAsset?.mediaType === "image"}
                videoRes={videoRes}
                videoDurationSec={videoDurationSec}
                videoFps={videoFps}
                videoRife={videoRife}
                onChangeVideoRes={setVideoRes}
                onChangeVideoDurationSec={setVideoDurationSec}
                onChangeVideoFps={setVideoFps}
                onChangeVideoRife={setVideoRife}
              />
            )}

            {isT2iImg2ImgMode && props.activeAsset && (
              <Img2ImgStrengthStrip
                activeAsset={props.activeAsset}
                denoiseStrength={props.denoiseStrength}
                busy={props.busy}
                onSetDenoiseStrength={props.onSetDenoiseStrength}
              />
            )}

            {props.referenceAsset && supportsRefAttach && (
              <ReferenceAssetChip
                referenceAsset={props.referenceAsset}
                busy={props.busy}
                onClearReference={props.onClearReference}
              />
            )}

            <MainPromptTextarea
              prompt={props.prompt}
              busy={props.busy}
              placeholder={placeholder}
              onChangePrompt={props.onChangePrompt}
              onKeyDown={handleKeyDown}
            />

            <ImageParamBar
              busy={props.busy}
              enhancingPrompt={props.enhancingPrompt}
              hasActiveAsset={props.hasActiveAsset}
              supportsRefAttach={supportsRefAttach}
              hasModels={modelOptions.length > 0}
              selectedValue={selectedValue}
              selectedModelLabel={selectedModelLabel}
              modelPopoverOptions={modelPopoverOptions}
              matchedAccelerator={matchedAccelerator}
              acceleratorActive={acceleratorActive}
              useAcceleratorLora={props.useAcceleratorLora}
              installingAcceleratorPackId={props.installingAcceleratorPackId}
              isVideoModel={Boolean(isVideoModel)}
              isGenerateMode={isGenerateMode}
              isT2iImg2ImgMode={isT2iImg2ImgMode}
              lockModeToEdit={lockModeToEdit}
              activeCap={activeCap}
              aspectRatio={props.aspectRatio}
              qualityPreset={props.qualityPreset}
              batchCount={props.batchCount}
              paramsOpen={paramsOpen}
              canSubmit={canSubmit}
              submitTitle={submitTitle}
              onImportBase={props.onImportBase}
              onPickReference={props.onPickReference}
              onOpenImageModels={props.onOpenImageModels}
              onSelectModelValue={handleSelectModelValue}
              onToggleAcceleratorLora={props.onToggleAcceleratorLora}
              onInstallAcceleratorPack={props.onInstallAcceleratorPack}
              onChangePromptMode={props.onChangePromptMode}
              onChangeAspectRatio={props.onChangeAspectRatio}
              onChangeQualityPreset={props.onChangeQualityPreset}
              onChangeBatchCount={props.onChangeBatchCount}
              onToggleParams={() => setParamsOpen((v) => !v)}
              onEnhancePrompt={props.onEnhancePrompt}
              onCancel={props.onCancel}
              onPrimarySubmit={handlePrimarySubmit}
            />
          </div>
        )}
      </div>

      <VideoWarningModal
        open={confirmVideoWarn}
        onClose={() => setConfirmVideoWarn(false)}
        onProceed={() => {
          setConfirmVideoWarn(false);
          triggerVideoSubmit();
        }}
      />
    </div>
  );
}
