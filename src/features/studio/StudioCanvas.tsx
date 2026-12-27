import { useEffect, useState, type DragEvent } from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Check,
  Copy,
  Download,
  FolderInput,
  FolderOpen,
  ImagePlus,
  Layers,
  RotateCcw,
  SplitSquareHorizontal,
  Trash2,
  Undo2,
  Upload,
  X,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import { Modal } from "@/core/components/Modal";
import { ProgressBar } from "@/core/components/ProgressBar";
import type {
  AppErrorPayload,
  OcrResult,
  OutpaintSpec,
  StudioAsset,
  StudioCollection,
} from "@/core/types/ipc";
import { CompareInspector } from "./CompareInspector";
import { EditToolbar } from "./EditToolbar";
import { formatElapsed, GeneratingStage } from "./GeneratingStage";
import { MaskOverlay } from "./MaskOverlay";
import { OutpaintOverlay } from "./OutpaintOverlay";
import { StudioToolPanelHost } from "./StudioToolPanelHost";
import { isSidePanelTool } from "./studioToolRegistry";
import { VideoPlayerStage } from "./VideoPlayerStage";
import {
  CHECKERBOARD_STYLE,
  copyImageUrlToClipboard,
  formatAssetMeta,
  formatBytesCompact,
  resolveAssetUrl,
} from "./studioUtils";
import type { ActiveStudioJob, StudioActiveTool } from "./useStudioStore";

interface StudioCanvasProps {
  activeAsset: StudioAsset | null;
  activeModelLabel: string;
  outpaintIsT2iFallback?: boolean;
  sessionAssets: StudioAsset[];
  compareBeforeAsset: StudioAsset | null;
  compareEnabled: boolean;
  pendingEditDecision: boolean;
  canRetryWithMask: boolean;
  pendingMaskBase64: string | null;
  jobPreviewDataUrl: string | null;
  collections: StudioCollection[];
  activeTool: StudioActiveTool;
  ocrResult?: OcrResult | null;
  ocrHighlightIndex?: number | null;
  onOcrHighlightChange?: (idx: number | null) => void;
  cutoutBg: string;
  activeJob: ActiveStudioJob | null;
  lastError: AppErrorPayload | null;
  noticeKey: string | null;
  onImportClick: () => void;
  onDropFile: (file: File) => void;
  onPasteFile: (file: File) => void;
  onOpenBatch: () => void;
  onSelectSessionAsset: (asset: StudioAsset) => void;
  onSelectTool: (tool: StudioActiveTool) => void;
  onExitAnnotate: () => void;
  onMaskChange: (mask: string | null) => void;
  onOutpaintSpecChange: (spec: OutpaintSpec) => void;
  onApplyOutpaint: (spec: OutpaintSpec) => void;
  onToggleCompare: () => void;
  onAcceptEdit: () => void;
  onRetryWithMask: () => Promise<void>;
  onRevertEdit: () => Promise<void>;
  onUndoPreviousVersion: () => void;
  onChangeCutoutBg: (bg: string) => void;
  onMoveAsset: (assetId: string, collectionId: string | null) => void;
  onRevealAsset: (assetId: string) => void;
  onExportAsset: (assetId: string, targetPath: string) => Promise<void>;
  onDeleteAsset: (assetId: string) => Promise<void>;
  onExtractVideoFrame?: (videoAssetId: string, pngDataUrl: string, timestampMs: number) => Promise<void>;
  onCancelJob: () => void;
  onClearError: () => void;
  onClearNotice: () => void;
}

const CUTOUT_SWATCHES = ["checkerboard", "#FFFFFF", "#111318", "#2563EB"];

export function StudioCanvas(props: StudioCanvasProps) {
  const { t } = useTranslation();
  const [dragging, setDragging] = useState(false);
  const [archiveOpen, setArchiveOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);
  const [elapsedSec, setElapsedSec] = useState(0);

  const busy = props.activeJob !== null;

  useEffect(() => {
    if (!props.activeJob) {
      setElapsedSec(0);
      return;
    }
    const base = props.activeJob.startedAtMs ?? Date.now();
    const tick = () => setElapsedSec(Math.max(0, Math.floor((Date.now() - base) / 1000)));
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [props.activeJob?.jobId, props.activeJob?.startedAtMs]);

  // Global Ctrl+V clipboard image paste inside Studio canvas view.
  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      const items = e.clipboardData?.items;
      if (!items) return;
      for (const item of items) {
        if (item.type.startsWith("image/")) {
          const file = item.getAsFile();
          if (file) {
            e.preventDefault();
            props.onPasteFile(file);
            return;
          }
        }
      }
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [props]);

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file && file.type.startsWith("image/")) {
      props.onDropFile(file);
    }
  };

  const handleCopy = async () => {
    if (!props.activeAsset) return;
    try {
      const url = resolveAssetUrl(props.activeAsset.filePath);
      await copyImageUrlToClipboard(
        url,
        props.activeAsset.operation === "bg_remove" ? props.cutoutBg : null,
      );
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Ignore clipboard failures in restricted environments.
    }
  };

  const handleExport = async () => {
    if (!props.activeAsset) return;
    const target = await save({
      filters: [
        { name: "PNG Image", extensions: ["png"] },
        { name: "JPEG Image", extensions: ["jpg", "jpeg"] },
        { name: "WebP Image", extensions: ["webp"] },
      ],
      defaultPath: `openloom_v${props.activeAsset.versionIndex}.png`,
    });
    if (typeof target === "string" && target) {
      await props.onExportAsset(props.activeAsset.id, target);
    }
  };

  const activeUrl = resolveAssetUrl(props.activeAsset?.filePath);
  const beforeUrl = resolveAssetUrl(props.compareBeforeAsset?.filePath);
  const isCutout = props.activeAsset?.operation === "bg_remove";

  return (
    <div
      onDragOver={(e) => {
        e.preventDefault();
        if (!dragging) setDragging(true);
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={handleDrop}
      className={`relative flex min-h-0 flex-1 flex-col gap-3 px-5 pt-3 pb-2 lg:px-7 transition ${
        dragging ? "bg-[var(--accent-soft)]/30" : ""
      }`}
    >
      {/* Top floating notifications: job progress (when editing an existing asset), error, or notice */}
      {props.activeJob && props.activeAsset && (
        <div className="bento-card mx-auto flex w-full max-w-lg items-center gap-3 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-1.5 text-xs">
          <span className="shrink-0 font-medium text-[var(--text-primary)]">
            {t(`studio.job.phase.${props.activeJob.phase}`, {
              defaultValue: props.activeJob.phase,
            })}
          </span>
          {props.activeJob.totalSteps > 1 && props.activeJob.currentStep > 0 && (
            <span className="shrink-0 tabular-nums text-[var(--text-muted)]">
              {props.activeJob.totalSteps > 10_000
                ? `${formatBytesCompact(props.activeJob.currentStep)} / ${formatBytesCompact(props.activeJob.totalSteps)}`
                : `${props.activeJob.currentStep}/${props.activeJob.totalSteps}`}
            </span>
          )}
          <div className="min-w-0 flex-1">
            <ProgressBar value={props.activeJob.percent} max={100} />
          </div>
          <span className="shrink-0 tabular-nums text-[var(--text-muted)]">
            {Math.round(props.activeJob.percent)}%
          </span>
          <span className="shrink-0 tabular-nums text-[var(--text-muted)]">
            {formatElapsed(elapsedSec)}
          </span>
          <button
            type="button"
            onClick={props.onCancelJob}
            title={t("studio.job.cancel")}
            className="rounded-full p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-muted)] hover:text-red-500 cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {props.lastError && (
        <div className="bento-card mx-auto flex w-full max-w-xl items-center justify-between gap-2 rounded-xl border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-600 dark:text-red-400">
          <span className="truncate">
            {t(`errors.${props.lastError.code}`, { defaultValue: props.lastError.message })}
          </span>
          <button type="button" onClick={props.onClearError} className="cursor-pointer">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {props.noticeKey && (
        <div className="bento-card mx-auto flex w-full max-w-xl items-center justify-between gap-2 rounded-xl border border-[var(--accent)]/30 bg-[var(--accent-soft)]/50 px-3 py-1.5 text-xs text-[var(--text-primary)]">
          <span>{t(props.noticeKey)}</span>
          <button type="button" onClick={props.onClearNotice} className="cursor-pointer">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Drag-over indicator */}
      {dragging && (
        <div className="pointer-events-none absolute inset-4 z-40 flex items-center justify-center rounded-2xl border-2 border-dashed border-[var(--accent)] bg-[var(--bg-surface)]/80 backdrop-blur-xs">
          <span className="text-sm font-medium text-[var(--text-primary)]">
            {t("studio.dropToImport")}
          </span>
        </div>
      )}

      {!props.activeAsset && props.activeJob ? (
        <GeneratingStage
          job={props.activeJob}
          previewDataUrl={props.jobPreviewDataUrl}
          onCancel={props.onCancelJob}
        />
      ) : !props.activeAsset ? (
        /* Empty canvas state */
        <div className="flex min-h-0 flex-1 items-center justify-center">
          <div className="bento-card flex max-w-md flex-col items-center gap-4 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-8 py-9 text-center">
            <div className="flex h-12 w-12 items-center justify-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-primary)]">
              <ImagePlus className="h-6 w-6" />
            </div>
            <div className="space-y-1.5">
              <h1 className="text-base font-semibold tracking-tight text-[var(--text-primary)]">
                {t("studio.emptyTitle")}
              </h1>
              <p className="text-xs leading-relaxed text-[var(--text-secondary)]">
                {t("studio.emptyDesc")}
              </p>
            </div>
            <div className="flex items-center gap-2 pt-1">
              <Button size="sm" onClick={props.onImportClick}>
                <Upload className="h-3.5 w-3.5" />
                <span>{t("studio.importImage")}</span>
              </Button>
              <Button variant="secondary" size="sm" onClick={props.onOpenBatch}>
                <Layers className="h-3.5 w-3.5" />
                <span>{t("studio.tools.batch")}</span>
              </Button>
            </div>
          </div>
        </div>
      ) : props.activeAsset.mediaType === "video" ? (
        <div className="relative flex min-h-0 flex-1 flex-col items-center gap-2.5 overflow-hidden">
          <VideoPlayerStage
            asset={props.activeAsset}
            busy={busy}
            onExtractFrame={(dataUrl, ts) =>
              props.onExtractVideoFrame
                ? props.onExtractVideoFrame(props.activeAsset!.id, dataUrl, ts)
                : Promise.resolve()
            }
            onRevealAsset={props.onRevealAsset}
            onExportAsset={props.onExportAsset}
          />
        </div>
      ) : (
        /* Active asset editing surface */
        <div className="relative flex min-h-0 flex-1 flex-col items-center gap-2.5">
          <EditToolbar
            activeTool={props.activeTool}
            busy={busy}
            onSelectTool={props.onSelectTool}
            onOpenBatch={props.onOpenBatch}
          />

          {/* Main Visual Viewport (single top toolbar + unified right vertical side panel per tool) */}
          <div className="flex min-h-0 w-full flex-1 items-stretch justify-center">
            {props.activeTool === "annotate" ? (
              <MaskOverlay
                imageUrl={activeUrl}
                naturalWidth={props.activeAsset.width}
                naturalHeight={props.activeAsset.height}
                initialMaskDataUrl={props.pendingMaskBase64}
                onMaskChange={props.onMaskChange}
                onExit={props.onExitAnnotate}
                busy={busy}
              />
            ) : props.activeTool === "outpaint" ? (
              <OutpaintOverlay
                imageUrl={activeUrl}
                origWidth={props.activeAsset.width}
                origHeight={props.activeAsset.height}
                activeModelLabel={props.activeModelLabel}
                isT2iFallback={props.outpaintIsT2iFallback}
                busy={busy}
                onSpecChange={props.onOutpaintSpecChange}
                onApply={props.onApplyOutpaint}
                onExit={() => props.onSelectTool("none")}
              />
            ) : isSidePanelTool(props.activeTool) ? (
              <div className="flex h-full min-h-0 w-full items-stretch gap-3 overflow-hidden">
                <div className="flex min-h-0 min-w-0 flex-1 items-center justify-center overflow-hidden">
                  <div
                    style={{
                      aspectRatio: `${Math.max(1, props.activeAsset.width)} / ${Math.max(1, props.activeAsset.height)}`,
                    }}
                    className="relative flex max-h-full max-w-full min-h-0 min-w-0 items-center justify-center"
                  >
                    <img
                      src={activeUrl}
                      alt={`V${props.activeAsset.versionIndex}`}
                      style={
                        isCutout && props.cutoutBg === "checkerboard"
                          ? CHECKERBOARD_STYLE
                          : isCutout
                            ? { backgroundColor: props.cutoutBg }
                            : undefined
                      }
                      className="h-full w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] object-contain"
                    />
                    {props.activeTool === "ocr" &&
                      props.ocrResult &&
                      props.ocrResult.blocks.length > 0 &&
                      props.ocrResult.imageWidth > 0 &&
                      props.ocrResult.imageHeight > 0 && (
                        <div className="pointer-events-none absolute inset-0 overflow-hidden rounded-xl">
                          {props.ocrResult.blocks.map((block, idx) => {
                            const active = props.ocrHighlightIndex === idx;
                            const left = (block.bbox[0] / props.ocrResult!.imageWidth) * 100;
                            const top = (block.bbox[1] / props.ocrResult!.imageHeight) * 100;
                            const width = (block.bbox[2] / props.ocrResult!.imageWidth) * 100;
                            const height = (block.bbox[3] / props.ocrResult!.imageHeight) * 100;
                            return (
                              <button
                                key={`${idx}-${block.bbox[0]}-${block.bbox[1]}`}
                                type="button"
                                title={block.text}
                                onMouseEnter={() => props.onOcrHighlightChange?.(idx)}
                                onMouseLeave={() => props.onOcrHighlightChange?.(null)}
                                onClick={() =>
                                  props.onOcrHighlightChange?.(active ? null : idx)
                                }
                                style={{
                                  left: `${left}%`,
                                  top: `${top}%`,
                                  width: `${width}%`,
                                  height: `${height}%`,
                                }}
                                className={`pointer-events-auto absolute rounded-[2px] border transition cursor-pointer ${
                                  active
                                    ? "border-[var(--accent)] bg-[var(--accent)]/25 ring-1 ring-[var(--accent)]"
                                    : "border-emerald-400/70 bg-emerald-400/10 hover:bg-emerald-400/20"
                                }`}
                              />
                            );
                          })}
                        </div>
                      )}
                  </div>
                </div>
                <StudioToolPanelHost activeTool={props.activeTool} asset={props.activeAsset} />
              </div>
            ) : props.compareEnabled && props.compareBeforeAsset && beforeUrl ? (
              <CompareInspector
                beforeUrl={beforeUrl}
                afterUrl={activeUrl}
                isCutout={isCutout}
                cutoutBg={props.cutoutBg}
                onChangeCutoutBg={props.onChangeCutoutBg}
                beforeLabel={t("studio.decision.before")}
                afterLabel={t("studio.decision.after")}
              />
            ) : (
              <div className="flex h-full min-h-0 w-full flex-col items-center justify-center gap-2">
                {isCutout && (
                  <div className="bento-card flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1">
                    {CUTOUT_SWATCHES.map((sw) => (
                      <button
                        key={sw}
                        type="button"
                        onClick={() => props.onChangeCutoutBg(sw)}
                        style={sw === "checkerboard" ? CHECKERBOARD_STYLE : { backgroundColor: sw }}
                        className={`h-4 w-4 rounded-full border cursor-pointer ${
                          props.cutoutBg === sw
                            ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/30"
                            : "border-[var(--border-subtle)]"
                        }`}
                      />
                    ))}
                    <input
                      type="color"
                      value={props.cutoutBg.startsWith("#") ? props.cutoutBg : "#ffffff"}
                      onChange={(e) => props.onChangeCutoutBg(e.target.value)}
                      className="h-4 w-4 cursor-pointer rounded-full border-0 bg-transparent p-0"
                    />
                  </div>
                )}
                <div className="flex min-h-0 flex-1 w-full items-center justify-center">
                  <img
                    src={activeUrl}
                    alt={`V${props.activeAsset.versionIndex}`}
                    style={
                      isCutout && props.cutoutBg === "checkerboard"
                        ? CHECKERBOARD_STYLE
                        : isCutout
                          ? { backgroundColor: props.cutoutBg }
                          : undefined
                    }
                    className="max-h-full max-w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] object-contain"
                  />
                </div>
              </div>
            )}
          </div>

          {/* Explicit Before/After Decision Bar right after an edit completes */}
          {props.pendingEditDecision && props.compareBeforeAsset && (
            <div className="bento-card flex flex-wrap items-center justify-center gap-2 rounded-full border border-[var(--accent)]/40 bg-[var(--bg-surface)] px-3 py-1.5 shadow-sm">
              <Button variant="primary" size="sm" onClick={props.onAcceptEdit}>
                <Check className="h-3.5 w-3.5" />
                <span>{t("studio.decision.acceptNew")}</span>
              </Button>
              {props.canRetryWithMask && (
                <Button variant="secondary" size="sm" onClick={() => void props.onRetryWithMask()}>
                  <RotateCcw className="h-3.5 w-3.5" />
                  <span>{t("studio.decision.retryWithMask")}</span>
                </Button>
              )}
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void props.onRevertEdit()}
                className="hover:border-red-500/40 hover:bg-red-500/10 hover:text-red-500"
              >
                <Undo2 className="h-3.5 w-3.5" />
                <span>{t("studio.decision.revertOriginal")}</span>
              </Button>
            </div>
          )}

          {/* Session thumbnail filmstrip when multiple images exist in this canvas */}
          {props.sessionAssets.length > 1 &&
            !props.pendingEditDecision &&
            props.activeTool !== "annotate" && (
            <div className="flex max-w-full items-center gap-1.5 overflow-x-auto px-2 py-0.5">
              {props.sessionAssets.map((item) => {
                const isSelected = item.id === props.activeAsset?.id;
                const thumb = resolveAssetUrl(item.thumbPath ?? item.filePath);
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => props.onSelectSessionAsset(item)}
                    className={`h-10 w-10 shrink-0 overflow-hidden rounded-lg border transition cursor-pointer ${
                      isSelected
                        ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/30"
                        : "border-[var(--border-subtle)] opacity-75 hover:opacity-100"
                    }`}
                  >
                    {thumb && (
                      <img src={thumb} alt={`V${item.versionIndex}`} className="h-full w-full object-cover" />
                    )}
                  </button>
                );
              })}
            </div>
          )}

          {/* Bottom minimal floating action capsule (hidden during focused Annotate mode) */}
          {props.activeTool !== "annotate" && (
          <div className="flex flex-wrap items-center justify-center gap-2">
            <div className="bento-card flex items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-1 text-xs">
              <span className="px-2 tabular-nums text-[11px] text-[var(--text-muted)]">
                V{props.activeAsset.versionIndex} ·{" "}
                {formatAssetMeta(
                  props.activeAsset.width,
                  props.activeAsset.height,
                  Number(props.activeAsset.fileSizeBytes),
                )}
              </span>

              <span aria-hidden="true" className="mx-1 h-3.5 w-px bg-[var(--border-subtle)]" />

              {props.compareBeforeAsset && (
                <>
                  <button
                    type="button"
                    onClick={props.onToggleCompare}
                    className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 transition cursor-pointer ${
                      props.compareEnabled
                        ? "bg-[var(--accent-soft)] text-[var(--text-primary)]"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]"
                    }`}
                  >
                    <SplitSquareHorizontal className="h-3.5 w-3.5" />
                    <span>{t("studio.compare.toggle")}</span>
                  </button>
                  {!props.pendingEditDecision && (
                    <button
                      type="button"
                      onClick={props.onUndoPreviousVersion}
                      title={t("studio.decision.undoToPrevious")}
                      className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <Undo2 className="h-3.5 w-3.5" />
                      <span>{t("studio.decision.undoShort")}</span>
                    </button>
                  )}
                </>
              )}

              <div className="relative">
                <button
                  type="button"
                  onClick={() => setArchiveOpen((v) => !v)}
                  className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  <FolderInput className="h-3.5 w-3.5" />
                  <span>{t("studio.archive")}</span>
                </button>
                {archiveOpen && (
                  <div className="bento-card animate-fade-in absolute bottom-full left-0 z-30 mb-2 w-44 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1 shadow-xl">
                    <button
                      type="button"
                      onClick={() => {
                        props.onMoveAsset(props.activeAsset!.id, null);
                        setArchiveOpen(false);
                      }}
                      className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
                    >
                      <span>{t("studio.inbox")}</span>
                      {props.activeAsset.collectionId === null && <Check className="h-3 w-3" />}
                    </button>
                    {props.collections.map((c) => (
                      <button
                        key={c.id}
                        type="button"
                        onClick={() => {
                          props.onMoveAsset(props.activeAsset!.id, c.id);
                          setArchiveOpen(false);
                        }}
                        className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
                      >
                        <span className="truncate">{c.name}</span>
                        {props.activeAsset!.collectionId === c.id && <Check className="h-3 w-3" />}
                      </button>
                    ))}
                  </div>
                )}
              </div>

              <button
                type="button"
                onClick={() => props.onRevealAsset(props.activeAsset!.id)}
                className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <FolderOpen className="h-3.5 w-3.5" />
                <span>{t("studio.openFolder")}</span>
              </button>

              <button
                type="button"
                onClick={() => void handleCopy()}
                className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                {copied ? <Check className="h-3.5 w-3.5 text-emerald-500" /> : <Copy className="h-3.5 w-3.5" />}
                <span>{copied ? t("common.copied") : t("common.copy")}</span>
              </button>

              <button
                type="button"
                onClick={() => void handleExport()}
                className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Download className="h-3.5 w-3.5" />
                <span>{t("studio.export")}</span>
              </button>

              <span aria-hidden="true" className="mx-1 h-3.5 w-px bg-[var(--border-subtle)]" />

              <button
                type="button"
                onClick={() => setConfirmDeleteOpen(true)}
                title={t("common.delete")}
                aria-label={t("common.delete")}
                className="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-red-500/15 hover:text-red-500 cursor-pointer"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>{t("common.delete")}</span>
              </button>
            </div>
          </div>
          )}

          <Modal
            open={confirmDeleteOpen}
            title={t("studio.deleteAssetTitle")}
            onClose={() => setConfirmDeleteOpen(false)}
            closeLabel={t("common.close")}
          >
            <div className="space-y-4">
              <p className="text-sm text-[var(--text-secondary)]">
                {t("studio.deleteAssetDesc")}
              </p>
              <div className="flex justify-end gap-2">
                <Button variant="secondary" onClick={() => setConfirmDeleteOpen(false)}>
                  {t("common.cancel")}
                </Button>
                <Button
                  variant="danger"
                  onClick={async () => {
                    const id = props.activeAsset?.id;
                    setConfirmDeleteOpen(false);
                    if (id) await props.onDeleteAsset(id);
                  }}
                >
                  {t("common.delete")}
                </Button>
              </div>
            </div>
          </Modal>
        </div>
      )}
    </div>
  );
}
