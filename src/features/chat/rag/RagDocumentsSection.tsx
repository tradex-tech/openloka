import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertCircle,
  CheckCircle2,
  FilePlus2,
  FolderSync,
  Loader2,
  Trash2,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { formatBytes } from "@/core/components/format";
import { ProgressBar } from "@/core/components/ProgressBar";
import type { RagDocumentRecord, RagIndexProgressEvent } from "@/core/types/ipc";
import { RagDocKindIcon } from "./CitationChipsBar";

interface RagDocumentsSectionProps {
  documents: RagDocumentRecord[];
  ingesting: boolean;
  indexProgress: RagIndexProgressEvent | null;
  error: string | null;
  onPickFiles: () => Promise<void>;
  onPickFolder: () => Promise<void>;
  onDropFiles: (files: FileList) => void;
  onDeleteDoc: (docId: string) => void;
}

export function RagDocumentsSection({
  documents,
  ingesting,
  indexProgress,
  error,
  onPickFiles,
  onPickFolder,
  onDropFiles,
  onDeleteDoc,
}: RagDocumentsSectionProps) {
  const { t } = useTranslation();
  const [dropActive, setDropActive] = useState(false);

  return (
    <>
      <div
        onDragOver={(e) => {
          if (e.dataTransfer.types.includes("Files")) {
            e.preventDefault();
            setDropActive(true);
          }
        }}
        onDragLeave={() => setDropActive(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDropActive(false);
          if (e.dataTransfer.files.length > 0) {
            onDropFiles(e.dataTransfer.files);
          }
        }}
        className={`rounded-2xl border-2 border-dashed p-4 text-center transition ${
          dropActive
            ? "border-[var(--accent)] bg-[var(--accent-soft)]/30"
            : "border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
        }`}
      >
        <div className="flex flex-wrap items-center justify-center gap-2">
          <Button
            size="sm"
            variant="primary"
            disabled={ingesting}
            onClick={() => void onPickFiles()}
          >
            <FilePlus2 className="h-3.5 w-3.5" />
            {t("chat.rag.addFilesBtn")}
          </Button>
          <Button
            size="sm"
            disabled={ingesting}
            onClick={() => void onPickFolder()}
          >
            <FolderSync className="h-3.5 w-3.5" />
            {t("chat.rag.syncFolderBtn")}
          </Button>
        </div>
        <p className="mt-2.5 text-xs font-medium text-[var(--text-primary)]">
          {t("chat.rag.dropzoneTitle")}
        </p>
        <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
          {t("chat.rag.dropzoneFormats")}
        </p>

        {ingesting && (
          <div className="mt-3 space-y-1.5 text-left">
            <div className="flex items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
              <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />
              <span className="truncate">
                {t(
                  indexProgress?.phase === "embedding"
                    ? "chat.rag.indexingPhaseEmbedding"
                    : "chat.rag.indexingPhaseParsing",
                  {
                    file: indexProgress?.fileName ?? "...",
                    current: indexProgress?.current ?? 1,
                    total: indexProgress?.total ?? 1,
                  },
                )}
              </span>
            </div>
            <ProgressBar value={indexProgress?.percent ?? 15} max={100} />
          </div>
        )}
      </div>

      {error && (
        <div className="flex items-start gap-2 rounded-xl border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-700 dark:text-red-300">
          <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span className="break-words">{error}</span>
        </div>
      )}

      <div className="space-y-2">
        <div className="text-xs font-semibold text-[var(--text-primary)]">
          {t("chat.rag.docsHeader", { count: documents.length })}
        </div>
        {documents.length === 0 ? (
          <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4 text-center text-xs leading-relaxed text-[var(--text-muted)]">
            {t("chat.rag.docsEmpty")}
          </div>
        ) : (
          <div className="space-y-1.5">
            {documents.map((doc) => (
              <div
                key={doc.id}
                className="flex items-center justify-between gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2.5"
              >
                <div className="flex min-w-0 flex-1 items-start gap-2.5">
                  <RagDocKindIcon kind={doc.docKind} className="mt-0.5 h-4 w-4 shrink-0" />
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="truncate text-xs font-semibold text-[var(--text-primary)]">
                        {doc.fileName}
                      </span>
                      {doc.ocrPages > 0 && (
                        <Badge className="border-[var(--accent)]/35 bg-[var(--accent-soft)] text-[var(--accent)]">
                          {t("chat.rag.docOcrBadge", { pages: doc.ocrPages })}
                        </Badge>
                      )}
                      {doc.status === "ready" ? (
                        <span className="inline-flex items-center gap-0.5 text-[10.5px] font-medium text-emerald-600 dark:text-emerald-400">
                          <CheckCircle2 className="h-3 w-3" />
                          {t("chat.rag.docReady")}
                        </span>
                      ) : doc.status === "failed" ? (
                        <Badge className="border-red-500/30 bg-red-500/10 text-red-700 dark:text-red-300">
                          {t("chat.rag.docFailed")}
                        </Badge>
                      ) : (
                        <Badge className="border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300">
                          {t("chat.rag.docIndexing")}
                        </Badge>
                      )}
                    </div>
                    <div className="mt-0.5 font-mono text-[10.5px] text-[var(--text-muted)]">
                      {formatBytes(doc.fileSizeBytes)} ·{" "}
                      {t("chat.rag.docMeta", {
                        tokens: doc.estimatedTokens.toLocaleString(),
                        parents: doc.parentCount,
                        children: doc.childCount,
                      })}
                    </div>
                    {doc.errorMessage && (
                      <div className="mt-1 text-[11px] text-red-600 dark:text-red-400">
                        {doc.errorMessage}
                      </div>
                    )}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => onDeleteDoc(doc.id)}
                  aria-label={t("common.delete")}
                  className="rounded-lg p-1.5 text-[var(--text-muted)] transition hover:bg-red-500/10 hover:text-red-500 cursor-pointer"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </>
  );
}
