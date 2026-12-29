import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArrowDown, Sparkles, Zap } from "lucide-react";
import { Button } from "@/core/components/Button";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { ChatImageAttachment } from "@/core/types/ipc";
import { useMcpStore } from "@/features/mcp/useMcpStore";
import { OnboardingBanner } from "@/features/onboarding/OnboardingBanner";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import {
  ChatComposer,
  fileToChatImageAttachment,
  MAX_CHAT_IMAGES,
} from "./ChatComposer";
import { ChatSidebar } from "./ChatSidebar";
import { EngineLogDrawer } from "./EngineLogDrawer";
import { MessageBubble } from "./MessageBubble";
import { CitationPreviewModal } from "./rag/CitationPreviewModal";
import { ProjectKnowledgeDrawer } from "./rag/ProjectKnowledgeDrawer";
import { useProjectRagStore } from "./rag/useProjectRagStore";
import { useChatStore } from "./useChatStore";

interface ChatPageProps {
  sidebarOpen: boolean;
  onNavigate?: (id: "models" | "hardware") => void;
  onOpenLauncher: () => void;
}

export function ChatPage({ sidebarOpen, onNavigate, onOpenLauncher }: ChatPageProps) {
  const { t } = useTranslation();
  const [pendingImages, setPendingImages] = useState<ChatImageAttachment[]>([]);
  const [dragOver, setDragOver] = useState(false);
  const [showSampling, setShowSampling] = useState(false);
  const [showLogs, setShowLogs] = useState(false);
  const [showJumpBtn, setShowJumpBtn] = useState(false);
  const lastPrewarmKeyRef = useRef<string>("");
  const scrollRef = useRef<HTMLDivElement>(null);
  const stickToBottomRef = useRef(true);

  const mcpTools = useMcpStore((s) => s.tools);
  const pendingApprovals = useMcpStore((s) => s.pendingApprovals);
  const loadMcpAll = useMcpStore((s) => s.loadAll);
  const resolveApproval = useMcpStore((s) => s.resolveApproval);
  const initApprovalListener = useMcpStore((s) => s.initApprovalListener);

  const {
    drawerOpen: showKnowledgeDrawer,
    activePreviewCitation,
    summariesByProject,
    setDrawerOpen: setShowKnowledgeDrawer,
    setActivePreviewCitation,
    loadProjectRag,
    initRagListeners,
  } = useProjectRagStore();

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

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    void initRagListeners().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
  }, [initRagListeners]);

  const appendImageFiles = useCallback(async (files: FileList | File[]) => {
    const arr = Array.from(files).filter((f) => f.type.startsWith("image/"));
    if (arr.length === 0) return;
    const processed: ChatImageAttachment[] = [];
    for (const f of arr) {
      const att = await fileToChatImageAttachment(f);
      if (att) processed.push(att);
    }
    if (processed.length === 0) return;
    setPendingImages((prev) => [...prev, ...processed].slice(0, MAX_CHAT_IMAGES));
  }, []);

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

  const activeConv = conversations.find((c) => c.id === activeConversationId) ?? null;
  const activeProject = activeConv?.projectId
    ? (projects.find((p) => p.id === activeConv.projectId) ?? null)
    : null;

  useEffect(() => {
    if (activeProject?.id) {
      void loadProjectRag(activeProject.id);
    }
  }, [activeProject?.id, loadProjectRag]);

  // Esc aborts active streaming generation (when drawers/popovers/modals are closed).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.key === "Escape" &&
        streamingRequestId &&
        !showLogs &&
        !showSampling &&
        !showKnowledgeDrawer &&
        !activePreviewCitation
      ) {
        e.preventDefault();
        void abort();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    abort,
    activePreviewCitation,
    showKnowledgeDrawer,
    showLogs,
    showSampling,
    streamingRequestId,
  ]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !stickToBottomRef.current) return;
    el.scrollTop = el.scrollHeight;
  }, [messages.length, streamingContent, streamingThinking]);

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

  const handleSend = (text: string) => {
    const imgs = pendingImages;
    setPendingImages([]);
    stickToBottomRef.current = true;
    void sendMessage(text, imgs);
  };

  const handleBindExistingProject = async (projectId: string) => {
    if (activeConv) {
      await moveConversationToProject(activeConv.id, projectId);
    } else {
      await createConversation(undefined, undefined, projectId);
    }
    await loadProjectRag(projectId);
  };

  const handleCreateAndBindProject = async (name: string) => {
    const created = await createProject(name);
    if (!created) return;
    if (activeConv) {
      await moveConversationToProject(activeConv.id, created.id);
    } else {
      await createConversation(undefined, undefined, created.id);
    }
    await loadProjectRag(created.id);
  };

  const lastAssistantIdx = (() => {
    for (let i = messages.length - 1; i >= 0; i -= 1) {
      if (messages[i].role === "assistant") return i;
    }
    return -1;
  })();

  const ragSummary = activeProject ? summariesByProject[activeProject.id] : undefined;
  const ragReadyDocCount = ragSummary?.readyDocumentCount ?? 0;

  return (
    <div className="flex h-full min-h-0 overflow-hidden bg-[var(--bg-canvas)]">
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
                    ? (runtimeStatus.activeModelName ?? t("chat.emptyReadyTitle"))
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
                  citations={m.citations}
                  onSelectCitation={setActivePreviewCitation}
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

        <ChatComposer
          isRunning={isRunning}
          supportsVision={runtimeStatus.supportsVision}
          streamingRequestId={streamingRequestId}
          activeConv={activeConv}
          activeProject={activeProject}
          ragReadyDocCount={ragReadyDocCount}
          showKnowledgeDrawer={showKnowledgeDrawer}
          onOpenKnowledgeDrawer={() => setShowKnowledgeDrawer(true)}
          showLogs={showLogs}
          onOpenLogs={() => setShowLogs(true)}
          showSampling={showSampling}
          onToggleSampling={() => setShowSampling((v) => !v)}
          onCloseSampling={() => setShowSampling(false)}
          samplingOverrides={samplingOverrides}
          onChangeSamplingOverrides={setSamplingOverrides}
          onSaveSystemPrompt={async (sys) => {
            if (!activeConv) return;
            await updateConversation(activeConv.id, { systemPrompt: sys });
          }}
          mcpTools={mcpTools}
          pendingApprovals={pendingApprovals}
          onResolveApproval={(approvalId, approved) =>
            void resolveApproval(approvalId, approved)
          }
          pendingImages={pendingImages}
          onRemovePendingImage={(i) =>
            setPendingImages((prev) => prev.filter((_, idx) => idx !== i))
          }
          onAppendImages={appendImageFiles}
          plan={runtimeStatus.plan}
          onOpenLauncher={onOpenLauncher}
          onSend={handleSend}
          onAbort={() => void abort()}
        />

        <EngineLogDrawer open={showLogs} onClose={() => setShowLogs(false)} />
        <ProjectKnowledgeDrawer
          open={showKnowledgeDrawer}
          onClose={() => setShowKnowledgeDrawer(false)}
          projects={projects}
          activeProject={activeProject}
          activeConversation={activeConv}
          onBindExistingProject={handleBindExistingProject}
          onCreateAndBindProject={handleCreateAndBindProject}
        />
        <CitationPreviewModal
          citation={activePreviewCitation}
          onClose={() => setActivePreviewCitation(null)}
        />
      </div>
    </div>
  );
}
