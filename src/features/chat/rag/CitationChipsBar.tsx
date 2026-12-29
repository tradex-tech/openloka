import { useTranslation } from "react-i18next";
import { BookOpen, FileCode2, FileSpreadsheet, FileText } from "lucide-react";
import type { RagCitation, RagDocumentKind } from "@/core/types/ipc";

export function RagDocKindIcon({
  kind,
  className = "h-3.5 w-3.5",
}: {
  kind: RagDocumentKind;
  className?: string;
}) {
  switch (kind) {
    case "excel":
      return <FileSpreadsheet className={`${className} text-emerald-500`} />;
    case "code":
      return <FileCode2 className={`${className} text-sky-500`} />;
    default:
      return <FileText className={`${className} text-[var(--accent)]`} />;
  }
}

interface CitationChipsBarProps {
  citations: RagCitation[];
  onSelect: (citation: RagCitation) => void;
}

export function CitationChipsBar({ citations, onSelect }: CitationChipsBarProps) {
  const { t } = useTranslation();
  if (citations.length === 0) return null;

  return (
    <div className="mt-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 p-2.5">
      <div className="mb-2 flex items-center gap-1.5 px-1 text-[11px] font-medium text-[var(--text-muted)]">
        <BookOpen className="h-3.5 w-3.5 text-[var(--accent)]" />
        <span>{t("chat.rag.citationsLabel", { count: citations.length })}</span>
      </div>
      <div className="flex flex-wrap gap-1.5">
        {citations.map((c) => {
          const isFullContext = c.rerankScore >= 0.9999;
          const pct = Math.max(1, Math.min(99, Math.round(c.rerankScore * 100)));
          return (
            <button
              key={`${c.citationIndex}-${c.parentBlockId}`}
              type="button"
              onClick={() => onSelect(c)}
              className="group/cite inline-flex max-w-full items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/65 px-2.5 py-1.5 text-left text-xs transition hover:border-[var(--accent)]/60 hover:bg-[var(--accent-soft)]/50 cursor-pointer"
            >
              <span className="shrink-0 rounded-md bg-[var(--accent)]/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--accent)]">
                S{c.citationIndex}
              </span>
              <RagDocKindIcon kind={c.docKind} className="h-3.5 w-3.5 shrink-0" />
              <span className="max-w-[180px] truncate font-medium text-[var(--text-primary)]">
                {c.fileName}
              </span>
              {c.locatorLabel && (
                <span className="max-w-[170px] truncate font-mono text-[10.5px] text-[var(--text-muted)]">
                  · {c.locatorLabel}
                </span>
              )}
              <span className="shrink-0 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.2 font-mono text-[10px] text-[var(--text-secondary)]">
                {isFullContext
                  ? t("chat.rag.citationFullContext")
                  : `${pct}%`}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
