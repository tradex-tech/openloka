import { useTranslation } from "react-i18next";
import { FolderSync, FolderPlus, RefreshCw, Trash2 } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import type { RagWatchedFolderRecord, RagWatchedFolderStatus } from "@/core/types/ipc";

interface RagWatchedFoldersSectionProps {
  folders: RagWatchedFolderRecord[];
  busyId: string | null;
  onBindFolder: () => void;
  onToggleEnabled: (folderId: string, enabled: boolean) => void;
  onRescan: (folderId: string) => void;
  onUnbind: (folderId: string) => void;
}

export function RagWatchedFoldersSection({
  folders,
  busyId,
  onBindFolder,
  onToggleEnabled,
  onRescan,
  onUnbind,
}: RagWatchedFoldersSectionProps) {
  const { t } = useTranslation();

  const renderStatusBadge = (status: RagWatchedFolderStatus) => {
    switch (status) {
      case "syncing":
        return (
          <Badge className="border-sky-500/35 bg-sky-500/12 text-sky-700 dark:text-sky-300">
            {t("chat.rag.watchStatusSyncing")}
          </Badge>
        );
      case "paused":
        return (
          <Badge className="border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)]">
            {t("chat.rag.watchStatusPaused")}
          </Badge>
        );
      case "error":
        return (
          <Badge className="border-red-500/35 bg-red-500/12 text-red-700 dark:text-red-300">
            {t("chat.rag.watchStatusError")}
          </Badge>
        );
      default:
        return (
          <Badge className="border-emerald-500/35 bg-emerald-500/12 text-emerald-700 dark:text-emerald-300">
            {t("chat.rag.watchStatusIdle")}
          </Badge>
        );
    }
  };

  return (
    <div
      data-testid="rag-watched-folders-section"
      className="space-y-2.5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
            <FolderSync className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>
              {t("chat.rag.watchTitle")}
              {folders.length > 0 ? ` (${folders.length})` : ""}
            </span>
          </div>
          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
            {t("chat.rag.watchDesc")}
          </p>
        </div>
        <Button
          size="sm"
          variant="secondary"
          disabled={busyId === "binding"}
          onClick={onBindFolder}
        >
          <FolderPlus className="h-3.5 w-3.5" />
          {t("chat.rag.watchBindBtn")}
        </Button>
      </div>

      {folders.length === 0 ? (
        <div className="rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-muted)]/30 px-3 py-2.5 text-[11px] text-[var(--text-muted)]">
          {t("chat.rag.watchEmpty")}
        </div>
      ) : (
        <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          {folders.map((folder) => {
            const isBusy = busyId === folder.id || folder.status === "syncing";
            return (
              <div key={folder.id} className="space-y-1.5 px-3 py-2.5 text-xs">
                <div className="flex items-center justify-between gap-2">
                  <span
                    title={folder.folderPath}
                    className="min-w-0 flex-1 truncate font-mono text-[11px] font-medium text-[var(--text-primary)]"
                  >
                    {folder.folderPath}
                  </span>
                  <div className="flex shrink-0 items-center gap-1.5">
                    {renderStatusBadge(folder.status)}
                    <button
                      type="button"
                      role="switch"
                      aria-checked={folder.enabled}
                      aria-label={t("chat.rag.watchToggleLabel")}
                      disabled={busyId === folder.id}
                      onClick={() => onToggleEnabled(folder.id, !folder.enabled)}
                      className={`relative inline-flex h-4.5 w-8 shrink-0 items-center rounded-full transition cursor-pointer disabled:opacity-50 ${
                        folder.enabled ? "bg-emerald-500" : "bg-[var(--bg-well)]"
                      }`}
                    >
                      <span
                        className={`inline-block h-3 w-3 transform rounded-full bg-white shadow-xs transition ${
                          folder.enabled ? "translate-x-4" : "translate-x-1"
                        }`}
                      />
                    </button>
                  </div>
                </div>

                <div className="flex items-center justify-between gap-2 text-[10.5px] text-[var(--text-muted)]">
                  <span className="font-mono tabular-nums">
                    {t("chat.rag.watchTrackedCount", {
                      count: folder.trackedFiles,
                    })}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => onRescan(folder.id)}
                      title={t("chat.rag.watchRescanBtn")}
                      className="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 text-[10.5px] text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer disabled:opacity-50"
                    >
                      <RefreshCw className={`h-2.5 w-2.5 ${isBusy ? "animate-spin" : ""}`} />
                      {t("chat.rag.watchRescanBtn")}
                    </button>
                    <button
                      type="button"
                      disabled={busyId === folder.id}
                      onClick={() => onUnbind(folder.id)}
                      title={t("chat.rag.watchUnbindBtn")}
                      className="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 text-[10.5px] text-[var(--text-secondary)] transition hover:border-red-500/40 hover:bg-red-500/10 hover:text-red-600 dark:hover:text-red-400 cursor-pointer disabled:opacity-50"
                    >
                      <Trash2 className="h-2.5 w-2.5" />
                      {t("chat.rag.watchUnbindBtn")}
                    </button>
                  </div>
                </div>

                {folder.lastError && (
                  <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-2 py-1 text-[10.5px] text-red-700 dark:text-red-300">
                    {folder.lastError}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
