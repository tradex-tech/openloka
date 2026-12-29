import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertTriangle,
  BookOpen,
  ImagePlus,
  Send,
  SlidersHorizontal,
  Square,
  Terminal,
  Wrench,
  X,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { BarcodeTickMeter } from "@/core/components/TelemetryWidgets";
import { tauriClient } from "@/core/ipc/tauriClient";
import type {
  ChatImageAttachment,
  Conversation,
  DualBrainConfig,
  LaunchPlan,
  McpToolApprovalRequest,
  McpToolInfo,
  Project,
  SamplingOverrides,
} from "@/core/types/ipc";
import { McpToolPopover } from "@/features/mcp/McpToolPopover";
import { ToolApprovalBanner } from "@/features/mcp/ToolApprovalBanner";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { SamplingPopover } from "./SamplingPopover";

export const MAX_CHAT_IMAGES = 4;
const RESIZE_THRESHOLD_BYTES = 1024 * 1024;
const MAX_IMAGE_DIM = 1280;

export async function fileToChatImageAttachment(
  file: File,
): Promise<ChatImageAttachment | null> {
  if (!file.type.startsWith("image/")) return null;
  const readDataUrl = () =>
    new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result ?? ""));
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(file);
    });

  const rawUrl = await readDataUrl();
  if (file.size <= RESIZE_THRESHOLD_BYTES) {
    return { dataUrl: rawUrl, mimeType: file.type, name: file.name || null };
  }

  return new Promise<ChatImageAttachment>((resolve) => {
    const img = new Image();
    img.onload = () => {
      const scale = Math.min(1, MAX_IMAGE_DIM / Math.max(img.width, img.height));
      const w = Math.max(1, Math.round(img.width * scale));
      const h = Math.max(1, Math.round(img.height * scale));
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        resolve({ dataUrl: rawUrl, mimeType: file.type, name: file.name || null });
        return;
      }
      ctx.drawImage(img, 0, 0, w, h);
      resolve({
        dataUrl: canvas.toDataURL("image/jpeg", 0.88),
        mimeType: "image/jpeg",
        name: file.name || null,
      });
    };
    img.onerror = () => {
      resolve({ dataUrl: rawUrl, mimeType: file.type, name: file.name || null });
    };
    img.src = rawUrl;
  });
}

interface ChatComposerProps {
  isRunning: boolean;
  supportsVision: boolean;
  streamingRequestId: string | null;
  activeConv: Conversation | null;
  activeProject: Project | null;
  ragReadyDocCount: number;
  showKnowledgeDrawer: boolean;
  onOpenKnowledgeDrawer: () => void;
  showLogs: boolean;
  onOpenLogs: () => void;
  showSampling: boolean;
  onToggleSampling: () => void;
  onCloseSampling: () => void;
  samplingOverrides: SamplingOverrides;
  onChangeSamplingOverrides: (next: SamplingOverrides) => void;
  onSaveSystemPrompt: (sys: string) => Promise<void>;
  mcpTools: McpToolInfo[];
  pendingApprovals: McpToolApprovalRequest[];
  onResolveApproval: (approvalId: string, approved: boolean) => void;
  pendingImages: ChatImageAttachment[];
  onRemovePendingImage: (idx: number) => void;
  onAppendImages: (files: FileList | File[]) => Promise<void>;
  plan: LaunchPlan | null;
  onOpenLauncher: () => void;
  onSend: (text: string) => void;
  onAbort: () => void;
}

export function ChatComposer({
  isRunning,
  supportsVision,
  streamingRequestId,
  activeConv,
  activeProject,
  ragReadyDocCount,
  showKnowledgeDrawer,
  onOpenKnowledgeDrawer,
  showLogs,
  onOpenLogs,
  showSampling,
  onToggleSampling,
  onCloseSampling,
  samplingOverrides,
  onChangeSamplingOverrides,
  onSaveSystemPrompt,
  mcpTools,
  pendingApprovals,
  onResolveApproval,
  pendingImages,
  onRemovePendingImage,
  onAppendImages,
  plan,
  onOpenLauncher,
  onSend,
  onAbort,
}: ChatComposerProps) {
  const { t } = useTranslation();
  const [input, setInput] = useState("");
  const [showMcpTools, setShowMcpTools] = useState(false);
  const [dualBrain, setDualBrain] = useState<DualBrainConfig | null>(null);
  const [brainSelection, setBrainSelection] = useState<"fast" | "auto" | "deep">("auto");
  const fileInputRef = useRef<HTMLInputElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void tauriClient
      .getDualBrainConfig()
      .then((cfg) => setDualBrain(cfg))
      .catch(() => setDualBrain(null));
  }, []);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
  }, [input]);

  const triggerSend = () => {
    if ((!input.trim() && pendingImages.length === 0) || !isRunning || streamingRequestId) {
      return;
    }
    const text = input;
    setInput("");
    onSend(text);
  };

  const gpuRatio =
    plan && plan.totalSystemRamBytes > 0
      ? Math.min(1, plan.estimatedGpuBytes / plan.totalSystemRamBytes)
      : 0;
  const ramRatio =
    plan && plan.totalSystemRamBytes > 0
      ? Math.min(1, plan.estimatedRamBytes / plan.totalSystemRamBytes)
      : 0;

  return (
    <div className="shrink-0 px-4 pb-4 pt-2 sm:px-6">
      <div className="relative mx-auto w-full max-w-[780px] space-y-2">
        <SamplingPopover
          open={showSampling}
          onClose={onCloseSampling}
          conversation={activeConv}
          inheritedProjectPrompt={activeProject?.systemPrompt ?? null}
          overrides={samplingOverrides}
          onChangeOverrides={onChangeSamplingOverrides}
          onSaveSystemPrompt={onSaveSystemPrompt}
        />
        <McpToolPopover
          open={showMcpTools}
          onClose={() => setShowMcpTools(false)}
          tools={mcpTools}
        />

        {pendingApprovals.map((req) => (
          <ToolApprovalBanner
            key={req.approvalId}
            request={req}
            onApprove={() => onResolveApproval(req.approvalId, true)}
            onDeny={() => onResolveApproval(req.approvalId, false)}
          />
        ))}

        <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 transition focus-within:border-[var(--accent)]/60">
          {pendingImages.length > 0 && (
            <div className="mb-2 space-y-1.5">
              <div className="flex flex-wrap items-center gap-2">
                {pendingImages.map((img, i) => (
                  <div key={i} className="group/thumb relative">
                    <img
                      src={img.dataUrl}
                      alt={img.name ?? `image-${i + 1}`}
                      className="h-14 w-14 rounded-lg border border-[var(--border-subtle)] object-cover"
                    />
                    <button
                      type="button"
                      onClick={() => onRemovePendingImage(i)}
                      aria-label={t("common.remove")}
                      className="absolute -right-1.5 -top-1.5 flex h-4 w-4 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-sm hover:bg-red-500 hover:text-white cursor-pointer"
                    >
                      <X className="h-2.5 w-2.5" />
                    </button>
                  </div>
                ))}
              </div>
              {isRunning && !supportsVision && (
                <div className="flex items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-500/10 px-2.5 py-1 text-[11px] text-amber-800 dark:text-amber-200">
                  <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                  <span>{t("chat.vlmUnsupportedNotice")}</span>
                </div>
              )}
            </div>
          )}

          <input
            ref={fileInputRef}
            type="file"
            accept="image/*"
            multiple
            className="hidden"
            onChange={(e) => {
              if (e.target.files) {
                void onAppendImages(e.target.files);
              }
              e.target.value = "";
            }}
          />

          <textarea
            ref={textareaRef}
            rows={1}
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onPaste={(e) => {
              const files = Array.from(e.clipboardData.files).filter((f) =>
                f.type.startsWith("image/"),
              );
              if (files.length > 0) {
                e.preventDefault();
                void onAppendImages(files);
              }
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                triggerSend();
              }
            }}
            placeholder={isRunning ? t("chat.placeholder") : t("chat.placeholderIdle")}
            className="max-h-40 min-h-[40px] w-full resize-none bg-transparent px-1.5 py-1 text-sm leading-relaxed text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
          />

          {/* Compact Inline Toolbar */}
          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
            <div className="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                disabled={pendingImages.length >= MAX_CHAT_IMAGES}
                title={t("chat.vlmAttachImage")}
                className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] disabled:opacity-40 cursor-pointer"
              >
                <ImagePlus className="h-3.5 w-3.5" />
                <span>{t("chat.vlmAttachImage")}</span>
              </button>

              <button
                type="button"
                onClick={() => {
                  setShowMcpTools(false);
                  onCloseSampling();
                  onOpenKnowledgeDrawer();
                }}
                className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
                  showKnowledgeDrawer || ragReadyDocCount > 0
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                }`}
              >
                <BookOpen className="h-3.5 w-3.5" />
                <span>{t("chat.rag.button")}</span>
                {ragReadyDocCount > 0 && (
                  <span className="rounded-full bg-[var(--accent)]/15 px-1.5 py-0.2 font-mono text-[10px] text-[var(--accent)]">
                    {ragReadyDocCount}
                  </span>
                )}
              </button>

              <button
                type="button"
                onClick={() => {
                  setShowMcpTools((v) => !v);
                  onCloseSampling();
                }}
                className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
                  showMcpTools
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                }`}
              >
                <Wrench className="h-3.5 w-3.5" />
                <span>{t("chat.mcpToolsButton")}</span>
                {mcpTools.length > 0 && (
                  <span className="rounded-full bg-[var(--accent)]/15 px-1.5 py-0.2 font-mono text-[10px] text-[var(--accent)]">
                    {mcpTools.length}
                  </span>
                )}
              </button>

              <button
                type="button"
                onClick={() => {
                  onToggleSampling();
                  setShowMcpTools(false);
                }}
                className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
                  showSampling
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                }`}
              >
                <SlidersHorizontal className="h-3.5 w-3.5" />
                <span>{t("chat.sampling")}</span>
              </button>

              <button
                type="button"
                onClick={onOpenLogs}
                className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
                  showLogs
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                }`}
              >
                <Terminal className="h-3.5 w-3.5" />
                <span>{t("chat.engineLogs")}</span>
              </button>

              {dualBrain?.enabled && (
                <SegmentedControl
                  ariaLabel={t("settings.dualBrainTitle")}
                  value={brainSelection}
                  onChange={(val) => {
                    setBrainSelection(val);
                    if (isTauriRuntime()) {
                      void tauriClient.setDualBrainConfig({
                        ...dualBrain,
                        routingMode: val === "auto" ? "auto" : "manual",
                      });
                    }
                  }}
                  options={[
                    { value: "fast", label: t("chat.brainFast") },
                    { value: "auto", label: t("chat.brainAuto") },
                    { value: "deep", label: t("chat.brainDeep") },
                  ]}
                />
              )}

              {isRunning && plan && (
                <button
                  type="button"
                  onClick={onOpenLauncher}
                  title={t("shell.openRuntimeDrawer")}
                  className="hidden items-center gap-2 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[11px] text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] sm:inline-flex cursor-pointer"
                >
                  <div className="w-12">
                    <BarcodeTickMeter
                      ticks={12}
                      heightClass="h-2.5"
                      segments={[
                        { ratio: gpuRatio, color: "var(--accent-sky)" },
                        { ratio: ramRatio, color: "var(--accent-amber)" },
                      ]}
                    />
                  </div>
                  <span className="font-mono tabular-nums">
                    {plan.contextLength >= 1024
                      ? `${Math.round(plan.contextLength / 1024)}K`
                      : plan.contextLength}
                  </span>
                </button>
              )}
            </div>

            <div className="flex items-center gap-2">
              <span className="hidden text-[11px] text-[var(--text-muted)] md:inline">
                {t("chat.composerHint")}
              </span>
              {streamingRequestId ? (
                <Button variant="danger" size="sm" onClick={onAbort}>
                  <Square className="h-3.5 w-3.5" />
                  {t("chat.abort")}
                </Button>
              ) : (
                <Button
                  variant="primary"
                  size="sm"
                  disabled={(!input.trim() && pendingImages.length === 0) || !isRunning}
                  onClick={triggerSend}
                >
                  <Send className="h-3.5 w-3.5" />
                  {t("chat.send")}
                </Button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
