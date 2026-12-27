import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertTriangle,
  ArrowDown,
  ImagePlus,
  Send,
  SlidersHorizontal,
  Sparkles,
  Square,
  Terminal,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { BarcodeTickMeter } from "@/core/components/TelemetryWidgets";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { ChatImageAttachment, DualBrainConfig } from "@/core/types/ipc";
import { McpToolPopover } from "@/features/mcp/McpToolPopover";
import { ToolApprovalBanner } from "@/features/mcp/ToolApprovalBanner";
import { useMcpStore } from "@/features/mcp/useMcpStore";
import { OnboardingBanner } from "@/features/onboarding/OnboardingBanner";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { ChatSidebar } from "./ChatSidebar";
import { EngineLogDrawer } from "./EngineLogDrawer";
import { MessageBubble } from "./MessageBubble";
import { SamplingPopover } from "./SamplingPopover";
import { useChatStore } from "./useChatStore";

const MAX_IMAGES = 4;
const RESIZE_THRESHOLD_BYTES = 1024 * 1024;
const MAX_IMAGE_DIM = 1280;

async function fileToChatImageAttachment(file: File): Promise<ChatImageAttachment | null> {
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

interface ChatPageProps {
  sidebarOpen: boolean;
  onNavigate?: (id: "models" | "hardware") => void;
  onOpenLauncher: () => void;
}

export function ChatPage({ sidebarOpen, onNavigate, onOpenLauncher }: ChatPageProps) {
  const { t } = useTranslation();
  const [input, setInput] = useState("");
  const [pendingImages, setPendingImages] = useState<ChatImageAttachment[]>([]);
  const [dragOver, setDragOver] = useState(false);
  const [showSampling, setShowSampling] = useState(false);
  const [showMcpTools, setShowMcpTools] = useState(false);
  const [showLogs, setShowLogs] = useState(false);
  const [showJumpBtn, setShowJumpBtn] = useState(false);
  const [dualBrain, setDualBrain] = useState<DualBrainConfig | null>(null);
  const [brainSelection, setBrainSelection] = useState<"fast" | "auto" | "deep">("auto");
  const fileInputRef = useRef<HTMLInputElement>(null);
  const lastPrewarmKeyRef = useRef<string>("");

  const mcpTools = useMcpStore((s) => s.tools);
  const pendingApprovals = useMcpStore((s) => s.pendingApprovals);
  const loadMcpAll = useMcpStore((s) => s.loadAll);
  const resolveApproval = useMcpStore((s) => s.resolveApproval);
  const initApprovalListener = useMcpStore((s) => s.initApprovalListener);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void tauriClient
      .getDualBrainConfig()
      .then((cfg) => setDualBrain(cfg))
      .catch(() => setDualBrain(null));
  }, []);

  useEffect(() => {
    void loadMcpAll();
    let cleanup: (() => void) | undefined;
    void initApprovalListener().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
  }, [initApprovalListener, loadMcpAll]);

  const appendImageFiles = useCallback(async (files: FileList | File[]) => {
    const arr = Array.from(files).filter((f) => f.type.startsWith("image/"));
    if (arr.length === 0) return;
    const processed: ChatImageAttachment[] = [];
    for (const f of arr) {
      const att = await fileToChatImageAttachment(f);
      if (att) processed.push(att);
    }
    if (processed.length === 0) return;
    setPendingImages((prev) => [...prev, ...processed].slice(0, MAX_IMAGES));
  }, []);

  const scrollRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const stickToBottomRef = useRef(true);

  const runtimeStatus = useRuntimeStore((s) => s.status);
  const {
    projects,
    conversations,
    activeConversationId,
    messages,
    streamingRequestId,
    streamingContent,
    streamingThinking,
    streamingToolEvents,
    samplingOverrides,
    error,
    setSamplingOverrides,
    loadProjects,
    createProject,
    updateProject,
    deleteProject,
    moveConversationToProject,
    loadConversations,
    selectConversation,
    createConversation,
    updateConversation,
    deleteConversation,
    deleteMessage,
    sendMessage,
    regenerateLast,
    abort,
    initListeners,
  } = useChatStore();

  useEffect(() => {
    void loadProjects();
    void loadConversations();
    let cleanup: (() => void) | undefined;
    void initListeners().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
  }, [initListeners, loadConversations, loadProjects]);

  // Esc aborts active streaming generation (when drawers/popovers are closed).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && streamingRequestId && !showLogs && !showSampling) {
        e.preventDefault();
        void abort();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [abort, showLogs, showSampling, streamingRequestId]);

  // Smart auto-scroll pauses when user scrolls up to read history.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !stickToBottomRef.current) return;
    el.scrollTop = el.scrollHeight;
  }, [messages.length, streamingContent, streamingThinking]);

  // Auto-grow composer height up to ~160px.
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
  }, [input]);

  const handleScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    const atBottom = distanceFromBottom < 80;
    stickToBottomRef.current = atBottom;
    setShowJumpBtn(!atBottom);
  };

  const jumpToBottom = () => {
    const el = scrollRef.current;
    if (!el) return;
    stickToBottomRef.current = true;
    setShowJumpBtn(false);
    el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
  };

  const isRunning = runtimeStatus.state === "running";

  // Debounced paste-time VLM background prefill: warm image tokens into slot 0 while user types.
  useEffect(() => {
    if (pendingImages.length === 0) {
      lastPrewarmKeyRef.current = "";
      return;
    }
    if (!isRunning || !runtimeStatus.supportsVision || streamingRequestId) {
      return;
    }
    const key = pendingImages
      .map((img) => `${img.dataUrl.length}:${img.dataUrl.slice(-32)}`)
      .join("|");
    if (key === lastPrewarmKeyRef.current) {
      return;
    }
    const timer = window.setTimeout(() => {
      lastPrewarmKeyRef.current = key;
      void tauriClient.prewarmChatImages(pendingImages).catch(() => {});
    }, 400);
    return () => window.clearTimeout(timer);
  }, [isRunning, pendingImages, runtimeStatus.supportsVision, streamingRequestId]);

  const handleSend = () => {
    if ((!input.trim() && pendingImages.length === 0) || !isRunning || streamingRequestId) return;
    const text = input;
    const imgs = pendingImages;
    setInput("");
    setPendingImages([]);
    stickToBottomRef.current = true;
    void sendMessage(text, imgs);
  };

  const activeConv = conversations.find((c) => c.id === activeConversationId) ?? null;
  const activeProject = activeConv?.projectId
    ? projects.find((p) => p.id === activeConv.projectId) ?? null
    : null;
  const lastAssistantIdx = (() => {
    for (let i = messages.length - 1; i >= 0; i -= 1) {
      if (messages[i].role === "assistant") return i;
    }
    return -1;
  })();

  const plan = runtimeStatus.plan;
  const gpuRatio =
    plan && plan.totalSystemRamBytes > 0
      ? Math.min(1, plan.estimatedGpuBytes / plan.totalSystemRamBytes)
      : 0;
  const ramRatio =
    plan && plan.totalSystemRamBytes > 0
      ? Math.min(1, plan.estimatedRamBytes / plan.totalSystemRamBytes)
      : 0;

  return (
    <div className="flex h-full min-h-0 overflow-hidden bg-[var(--bg-canvas)]">
      {/* Single Collapsible Session Sidebar with Projects / Groups */}
      {sidebarOpen && (
        <ChatSidebar
          projects={projects}
          conversations={conversations}
          activeConversationId={activeConversationId}
          onSelectConversation={(id) => void selectConversation(id)}
          onCreateConversation={(projectId) =>
            void createConversation(undefined, undefined, projectId)
          }
          onDeleteConversation={(id) => void deleteConversation(id)}
          onMoveConversation={(convId, projectId) =>
            void moveConversationToProject(convId, projectId)
          }
          onCreateProject={createProject}
          onUpdateProject={updateProject}
          onDeleteProject={deleteProject}
        />
      )}

      {/* Main Zero-Occlusion Chat Column */}
      <div
        className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
        onDragOver={(e) => {
          if (e.dataTransfer.types.includes("Files")) {
            e.preventDefault();
            setDragOver(true);
          }
        }}
        onDragLeave={(e) => {
          if (e.currentTarget === e.target) setDragOver(false);
        }}
        onDrop={(e) => {
          e.preventDefault();
          setDragOver(false);
          if (e.dataTransfer.files.length > 0) {
            void appendImageFiles(e.dataTransfer.files);
          }
        }}
      >
        {dragOver && (
          <div className="pointer-events-none absolute inset-3 z-40 flex items-center justify-center rounded-2xl border-2 border-dashed border-[var(--accent)] bg-[var(--accent)]/10 text-sm font-medium text-[var(--accent)]">
            {t("chat.vlmDropHint")}
          </div>
        )}
        {/* Scrollable Message Viewport */}
        <div
          ref={scrollRef}
          onScroll={handleScroll}
          className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-6"
        >
          <div className="mx-auto flex w-full max-w-[780px] flex-col gap-5">
            {onNavigate && <OnboardingBanner onNavigate={onNavigate} />}

            {messages.length === 0 && !streamingRequestId ? (
              <div className="flex flex-col items-center justify-center py-16 text-center sm:py-24">
                <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs">
                  <Sparkles className="h-5 w-5 text-[var(--accent)]" />
                </div>
                <h1 className="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                  {isRunning
                    ? runtimeStatus.activeModelName ?? t("chat.emptyReadyTitle")
                    : t("chat.emptyIdleTitle")}
                </h1>
                <p className="mt-2 max-w-md text-sm text-[var(--text-muted)]">
                  {isRunning ? t("chat.emptyReadyDesc") : t("chat.noModelBanner")}
                </p>
                {!isRunning && (
                  <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
                    <Button variant="primary" size="sm" onClick={onOpenLauncher}>
                      <Zap className="h-3.5 w-3.5" />
                      {t("chat.openLauncherBtn")}
                    </Button>
                    {onNavigate && (
                      <Button size="sm" onClick={() => onNavigate("models")}>
                        {t("chat.onboardingActionModel")}
                      </Button>
                    )}
                  </div>
                )}
              </div>
            ) : (
              messages.map((m, idx) => (
                <MessageBubble
                  key={m.id}
                  role={m.role}
                  content={m.content}
                  thinkingContent={m.thinkingContent}
                  metrics={m.metrics}
                  attachments={m.attachments}
                  canRegenerate={idx === lastAssistantIdx && !streamingRequestId && isRunning}
                  onRegenerate={() => void regenerateLast()}
                  onDelete={() => void deleteMessage(m.id)}
                />
              ))
            )}

            {streamingRequestId && (
              <MessageBubble
                role="assistant"
                content={streamingContent}
                thinkingContent={streamingThinking}
                toolEvents={streamingToolEvents}
                streaming
              />
            )}

            {error && (
              <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-700 dark:text-red-300">
                {t(`errors.${error}`, { defaultValue: error })}
              </div>
            )}
          </div>
        </div>

        {/* Floating Jump-to-Bottom Pill */}
        {showJumpBtn && (
          <button
            type="button"
            onClick={jumpToBottom}
            className="bento-card absolute bottom-36 left-1/2 z-20 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-muted)] cursor-pointer"
          >
            <ArrowDown className="h-3.5 w-3.5" />
            <span>{t("chat.jumpToBottom")}</span>
          </button>
        )}

        {/* Pinned Bottom Composer Surface */}
        <div className="shrink-0 px-4 pb-4 pt-2 sm:px-6">
          <div className="relative mx-auto w-full max-w-[780px] space-y-2">
            {/* Tier-2 Upward Floating Popovers anchored above approval banner & composer */}
            <SamplingPopover
              open={showSampling}
              onClose={() => setShowSampling(false)}
              conversation={activeConv}
              inheritedProjectPrompt={activeProject?.systemPrompt ?? null}
              overrides={samplingOverrides}
              onChangeOverrides={setSamplingOverrides}
              onSaveSystemPrompt={async (sys) => {
                if (!activeConv) return;
                await updateConversation(activeConv.id, { systemPrompt: sys });
              }}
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
                onApprove={() => void resolveApproval(req.approvalId, true)}
                onDeny={() => void resolveApproval(req.approvalId, false)}
              />
            ))}

            <div className="relative">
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
                            onClick={() =>
                              setPendingImages((prev) => prev.filter((_, idx) => idx !== i))
                            }
                            aria-label={t("common.remove")}
                            className="absolute -right-1.5 -top-1.5 flex h-4 w-4 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-sm hover:bg-red-500 hover:text-white cursor-pointer"
                          >
                            <X className="h-2.5 w-2.5" />
                          </button>
                        </div>
                      ))}
                    </div>
                    {isRunning && !runtimeStatus.supportsVision && (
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
                      void appendImageFiles(e.target.files);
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
                      void appendImageFiles(files);
                    }
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      handleSend();
                    }
                  }}
                  placeholder={
                    isRunning ? t("chat.placeholder") : t("chat.placeholderIdle")
                  }
                  className="max-h-40 min-h-[40px] w-full resize-none bg-transparent px-1.5 py-1 text-sm leading-relaxed text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
                />

                {/* Compact Inline Toolbar */}
                <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => fileInputRef.current?.click()}
                      disabled={pendingImages.length >= MAX_IMAGES}
                      title={t("chat.vlmAttachImage")}
                      className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] disabled:opacity-40 cursor-pointer"
                    >
                      <ImagePlus className="h-3.5 w-3.5" />
                      <span>{t("chat.vlmAttachImage")}</span>
                    </button>

                    <button
                      type="button"
                      onClick={() => {
                        setShowMcpTools((v) => !v);
                        setShowSampling(false);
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
                        setShowSampling((v) => !v);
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
                      onClick={() => setShowLogs(true)}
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
                      <Button variant="danger" size="sm" onClick={() => void abort()}>
                        <Square className="h-3.5 w-3.5" />
                        {t("chat.abort")}
                      </Button>
                    ) : (
                      <Button
                        variant="primary"
                        size="sm"
                        disabled={(!input.trim() && pendingImages.length === 0) || !isRunning}
                        onClick={handleSend}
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
        </div>

        {/* Right Slide-Over Engine Logs Drawer */}
        <EngineLogDrawer open={showLogs} onClose={() => setShowLogs(false)} />
      </div>
    </div>
  );
}
