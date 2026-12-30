import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { BookOpen, FolderPlus, ShieldCheck, Trash2 } from "lucide-react";
import { Button } from "@/core/components/Button";
import { PolicyManagedBadge } from "@/core/components/PolicyManagedBadge";
import { SelectPopover } from "@/core/components/SelectPopover";
import { SlideOverDrawer } from "@/core/components/SlideOverDrawer";
import type { Conversation, Project, RagRouteTier } from "@/core/types/ipc";
import {
  findPolicyLock,
  useRuntimeContextStore,
} from "@/features/settings/useRuntimeContextStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { RagDocumentsSection } from "./RagDocumentsSection";
import { RagEngineStatusCard } from "./RagEngineStatusCard";
import { RagWatchedFoldersSection } from "./RagWatchedFoldersSection";
import { useProjectRagStore } from "./useProjectRagStore";

const SUPPORTED_DOC_EXTENSIONS = [
  "pdf", "xlsx", "xls", "ods", "csv", "tsv", "docx", "md", "mdx", "rst", "txt",
  "log", "rs", "ts", "tsx", "js", "jsx", "py", "go", "java", "kt", "c", "cc",
  "cpp", "h", "hpp", "cs", "swift", "sql", "toml", "yaml", "yml", "json", "sh",
  "ps1", "html", "css",
];

interface ProjectKnowledgeDrawerProps {
  open: boolean;
  onClose: () => void;
  projects: Project[];
  activeProject: Project | null;
  activeConversation: Conversation | null;
  onBindExistingProject: (projectId: string) => Promise<void>;
  onCreateAndBindProject: (name: string) => Promise<void>;
}

export function ProjectKnowledgeDrawer({
  open,
  onClose,
  projects,
  activeProject,
  activeConversation,
  onBindExistingProject,
  onCreateAndBindProject,
}: ProjectKnowledgeDrawerProps) {
  const { t } = useTranslation();
  const [selectedExistingId, setSelectedExistingId] = useState("");
  const [newProjectName, setNewProjectName] = useState("");

  const {
    engineStatus,
    engineProgress,
    installingEngine,
    npuStatus,
    npuProgress,
    installingNpu,
    summariesByProject,
    documentsByProject,
    watchedFoldersByProject,
    folderBusyId,
    indexProgress,
    ingesting,
    error,
    refreshEngineStatus,
    installEngine,
    installNpuAccelerator,
    toggleNpuAccelerator,
    loadProjectRag,
    toggleStrictGrounding,
    ingestPaths,
    ingestDroppedFiles,
    bindWatchedFolder,
    toggleWatchedFolder,
    rescanWatchedFolder,
    removeWatchedFolder,
    deleteDocument,
    clearProject,
  } = useProjectRagStore();

  useEffect(() => {
    if (!open) return;
    void refreshEngineStatus();
    if (activeProject) {
      void loadProjectRag(activeProject.id);
    } else if (projects.length > 0 && !selectedExistingId) {
      setSelectedExistingId(projects[0].id);
    }
  }, [activeProject, loadProjectRag, open, projects, refreshEngineStatus, selectedExistingId]);

  const projectId = activeProject?.id ?? "";
  const summary = projectId ? summariesByProject[projectId] : undefined;
  const documents = projectId ? (documentsByProject[projectId] ?? []) : [];
  const watchedFolders = projectId ? (watchedFoldersByProject[projectId] ?? []) : [];
  const effectivePolicy = useRuntimeContextStore((s) => s.context.effectivePolicy);
  const lockedKeys = useRuntimeContextStore((s) => s.context.lockedKeys);
  const knowledgeSources = useRuntimeContextStore((s) => s.context.knowledgeSources);
  const sharedSources = knowledgeSources.filter((s) => s.kind !== "local_project");
  const strictLock = findPolicyLock(lockedKeys, "forceRagStrictGrounding");
  const strictEnforced = effectivePolicy.forceRagStrictGrounding;
  const effectiveStrict = strictEnforced || Boolean(summary?.strictGrounding);

  const renderTierLabel = (tier?: RagRouteTier) => {
    switch (tier) {
      case "agentic_tools":
        return t("chat.rag.tierAgentic");
      case "hybrid_rerank":
        return t("chat.rag.tierHybrid");
      default:
        return t("chat.rag.tierFullKv");
    }
  };

  const handlePickFiles = async () => {
    if (!projectId || !isTauriRuntime()) return;
    const picked = await openDialog({
      multiple: true,
      directory: false,
      filters: [{ name: "Documents & Code", extensions: SUPPORTED_DOC_EXTENSIONS }],
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    if (paths.length > 0) {
      await ingestPaths(projectId, paths);
    }
  };

  const handlePickFolderOnce = async () => {
    if (!projectId || !isTauriRuntime()) return;
    const picked = await openDialog({ multiple: false, directory: true });
    if (typeof picked === "string" && picked.trim()) {
      await ingestPaths(projectId, [picked]);
    }
  };

  const handleBindLiveFolder = async () => {
    if (!projectId || !isTauriRuntime()) return;
    const picked = await openDialog({ multiple: false, directory: true });
    if (typeof picked === "string" && picked.trim()) {
      await bindWatchedFolder(projectId, picked);
    }
  };

  return (
    <SlideOverDrawer
      open={open}
      onClose={onClose}
      closeLabel={t("common.close")}
      title={
        activeProject
          ? `${t("chat.rag.drawerTitle")} · ${activeProject.name}`
          : t("chat.rag.drawerTitle")
      }
      subtitle={t("chat.rag.drawerSubtitle")}
      widthClass="w-full max-w-[540px]"
      headerActions={
        activeProject && (documents.length > 0 || watchedFolders.length > 0) ? (
          <Button
            size="sm"
            variant="ghost"
            disabled={ingesting}
            onClick={() => void clearProject(activeProject.id)}
          >
            <Trash2 className="h-3.5 w-3.5" />
            {t("chat.rag.clearAllBtn")}
          </Button>
        ) : undefined
      }
    >
      {!activeProject ? (
        <div className="space-y-4">
          <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 p-4">
            <div className="mb-2 flex items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
              <BookOpen className="h-4 w-4 text-[var(--accent)]" />
              <span>{t("chat.rag.noProjectTitle")}</span>
            </div>
            <p className="text-xs leading-relaxed text-[var(--text-secondary)]">
              {t("chat.rag.noProjectDesc")}
            </p>
          </div>

          {projects.length > 0 && (
            <div className="space-y-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
              <div className="text-xs font-semibold text-[var(--text-primary)]">
                {t("chat.rag.attachExistingLabel")}
              </div>
              <div className="flex items-center gap-2">
                <div className="min-w-0 flex-1">
                  <SelectPopover
                    variant="field"
                    ariaLabel={t("chat.rag.attachExistingLabel")}
                    value={selectedExistingId}
                    onChange={setSelectedExistingId}
                    options={projects.map((p) => ({ value: p.id, label: p.name }))}
                  />
                </div>
                <Button
                  size="sm"
                  variant="primary"
                  disabled={!selectedExistingId}
                  onClick={() => void onBindExistingProject(selectedExistingId)}
                >
                  {t("chat.rag.attachBtn")}
                </Button>
              </div>
            </div>
          )}

          <div className="space-y-2.5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
            <div className="text-xs font-semibold text-[var(--text-primary)]">
              {t("chat.rag.orCreateNew")}
            </div>
            <input
              type="text"
              value={newProjectName}
              onChange={(e) => setNewProjectName(e.target.value)}
              placeholder={
                activeConversation?.title && activeConversation.title !== "New Chat"
                  ? activeConversation.title
                  : t("chat.rag.createProjectPlaceholder")
              }
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
            />
            <Button
              size="sm"
              variant="primary"
              onClick={() => {
                const fallback =
                  activeConversation?.title && activeConversation.title !== "New Chat"
                    ? activeConversation.title
                    : "Project KB";
                void onCreateAndBindProject(newProjectName.trim() || fallback);
                setNewProjectName("");
              }}
            >
              <FolderPlus className="h-3.5 w-3.5" />
              {t("chat.rag.createAndBindBtn")}
            </Button>
          </div>
        </div>
      ) : (
        <div className="space-y-4">
          <RagEngineStatusCard
            engineStatus={engineStatus}
            engineProgress={engineProgress}
            installingEngine={installingEngine}
            npuStatus={npuStatus}
            npuProgress={npuProgress}
            installingNpu={installingNpu}
            allowRemoteDownloads={effectivePolicy.allowRemoteDownloads}
            onInstallEngine={() => void installEngine()}
            onInstallNpu={() => void installNpuAccelerator()}
            onToggleNpu={(en) => void toggleNpuAccelerator(en)}
          />

          {sharedSources.length > 0 && (
            <div className="space-y-1.5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 p-3">
              <div className="text-[11px] font-semibold text-[var(--text-primary)]">
                {t("governance.sharedKbTitle", { count: sharedSources.length })}
              </div>
              {sharedSources.map((kb) => (
                <div
                  key={kb.sourceId}
                  className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                >
                  <span className="truncate font-medium text-[var(--text-primary)]">
                    {kb.label}
                  </span>
                  <span className="shrink-0 font-mono text-[11px] text-[var(--text-muted)]">
                    {kb.docCount} docs
                  </span>
                </div>
              ))}
            </div>
          )}

          <div className="grid grid-cols-2 gap-2">
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
              <div className="text-[10.5px] text-[var(--text-muted)]">{t("chat.rag.statsDocs")}</div>
              <div className="mt-0.5 font-mono text-sm font-semibold text-[var(--text-primary)]">
                {summary?.readyDocumentCount ?? 0} / {summary?.documentCount ?? 0}
              </div>
            </div>
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
              <div className="text-[10.5px] text-[var(--text-muted)]">{t("chat.rag.statsBlocks")}</div>
              <div className="mt-0.5 font-mono text-sm font-semibold text-[var(--text-primary)]">
                {summary?.parentBlockCount ?? 0} / {summary?.childChunkCount ?? 0}
              </div>
            </div>
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
              <div className="text-[10.5px] text-[var(--text-muted)]">{t("chat.rag.statsTokens")}</div>
              <div className="mt-0.5 font-mono text-sm font-semibold text-[var(--text-primary)]">
                {(summary?.totalEstimatedTokens ?? 0).toLocaleString()} tok
              </div>
            </div>
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
              <div className="text-[10.5px] text-[var(--text-muted)]">{t("chat.rag.statsRoute")}</div>
              <div className="mt-0.5 truncate text-xs font-semibold text-[var(--accent)]">
                {renderTierLabel(summary?.recommendedTier)}
              </div>
            </div>
          </div>

          <div className="flex items-start justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-500" />
                <span>{t("chat.rag.strictTitle")}</span>
                {strictLock && <PolicyManagedBadge source={strictLock.source} />}
              </div>
              <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
                {t("chat.rag.strictDesc")}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              disabled={strictEnforced}
              aria-checked={effectiveStrict}
              onClick={() => {
                if (strictEnforced) return;
                void toggleStrictGrounding(projectId, !summary?.strictGrounding);
              }}
              className={`relative mt-0.5 inline-flex h-5 w-9 shrink-0 items-center rounded-full transition ${
                strictEnforced ? "cursor-not-allowed opacity-70" : "cursor-pointer"
              } ${effectiveStrict ? "bg-emerald-500" : "bg-[var(--bg-well)]"}`}
            >
              <span
                className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition ${
                  effectiveStrict ? "translate-x-4.5" : "translate-x-1"
                }`}
              />
            </button>
          </div>

          <RagWatchedFoldersSection
            folders={watchedFolders}
            busyId={folderBusyId}
            onBindFolder={() => void handleBindLiveFolder()}
            onToggleEnabled={(fid, en) => void toggleWatchedFolder(projectId, fid, en)}
            onRescan={(fid) => void rescanWatchedFolder(projectId, fid)}
            onUnbind={(fid) => void removeWatchedFolder(projectId, fid)}
          />

          <RagDocumentsSection
            documents={documents}
            ingesting={ingesting}
            indexProgress={indexProgress}
            error={error}
            onPickFiles={handlePickFiles}
            onPickFolder={handlePickFolderOnce}
            onDropFiles={(files) => void ingestDroppedFiles(projectId, files)}
            onDeleteDoc={(docId) => void deleteDocument(projectId, docId)}
          />
        </div>
      )}
    </SlideOverDrawer>
  );
}
