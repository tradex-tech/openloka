import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { CheckCircle2, Layers } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { CopyButton } from "@/core/components/CopyButton";
import { Modal } from "@/core/components/Modal";
import type { RagCitation } from "@/core/types/ipc";
import { CodeBlock } from "../CodeBlock";
import { parseMarkdownBlocks, type MarkdownBlock } from "../markdown";
import { RagDocKindIcon } from "./CitationChipsBar";

interface CitationPreviewModalProps {
  citation: RagCitation | null;
  onClose: () => void;
}

function highlightExcerptText(text: string, snippet: string): ReactNode {
  const cleanSnippet = snippet.trim();
  if (cleanSnippet.length < 6) return text;
  const probe = cleanSnippet.slice(0, Math.min(48, cleanSnippet.length));
  const idx = text.toLowerCase().indexOf(probe.toLowerCase());
  if (idx < 0) return text;
  const end = Math.min(text.length, idx + cleanSnippet.length);
  return (
    <>
      {text.slice(0, idx)}
      <mark className="rounded-sm bg-[var(--accent)]/20 px-1 py-0.5 text-[var(--text-primary)] ring-1 ring-[var(--accent)]/40">
        {text.slice(idx, end)}
      </mark>
      {text.slice(end)}
    </>
  );
}

function renderParentBlock(block: MarkdownBlock, idx: number, excerpt: string): ReactNode {
  switch (block.type) {
    case "code":
      return <CodeBlock key={idx} language={block.language} code={block.code} />;
    case "heading":
      return (
        <h4
          key={idx}
          className="mt-2.5 text-sm font-semibold tracking-tight text-[var(--text-primary)]"
        >
          {block.text}
        </h4>
      );
    case "hr":
      return <hr key={idx} className="my-2.5 border-[var(--border-subtle)]" />;
    case "blockquote":
      return (
        <blockquote
          key={idx}
          className="my-2 border-l-2 border-[var(--accent)]/50 pl-3 text-xs text-[var(--text-secondary)] italic"
        >
          {block.lines.map((l, j) => (
            <div key={j}>{highlightExcerptText(l, excerpt)}</div>
          ))}
        </blockquote>
      );
    case "list":
      return (
        <ul key={idx} className="my-2 list-disc space-y-1 pl-5 text-xs text-[var(--text-primary)]">
          {block.items.map((item, j) => (
            <li key={j}>{highlightExcerptText(item, excerpt)}</li>
          ))}
        </ul>
      );
    case "table":
      return (
        <div
          key={idx}
          className="my-2.5 overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
        >
          <table className="w-full border-collapse text-xs">
            <thead className="bg-[var(--bg-muted)]">
              <tr>
                {block.headers.map((h, j) => (
                  <th
                    key={j}
                    className="border-b border-[var(--border-subtle)] px-3 py-2 text-left font-semibold text-[var(--text-primary)]"
                  >
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, r) => {
                const normalizedExcerpt = excerpt
                  .replace(/^\|\s*|\s*\|$/g, "")
                  .trim()
                  .toLowerCase();
                const rowJoined = row.map((c) => c.trim()).join(" | ").toLowerCase();
                const firstCell = (row[0] ?? "").trim().toLowerCase();
                const hit =
                  normalizedExcerpt.length >= 4 &&
                  (rowJoined.includes(normalizedExcerpt.slice(0, 24)) ||
                    normalizedExcerpt.includes(rowJoined) ||
                    (firstCell.length >= 3 &&
                      normalizedExcerpt.includes(firstCell) &&
                      row.slice(1).some((c) => {
                        const v = c.trim().toLowerCase();
                        return v.length >= 3 && normalizedExcerpt.includes(v);
                      })));
                return (
                  <tr
                    key={r}
                    className={`border-b border-[var(--border-subtle)] last:border-b-0 ${
                      hit ? "bg-[var(--accent)]/14 font-semibold" : ""
                    }`}
                  >
                    {row.map((cell, c) => (
                      <td key={c} className="px-3 py-1.5 text-[var(--text-secondary)]">
                        {cell}
                      </td>
                    ))}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      );
    case "paragraph":
      return (
        <p key={idx} className="whitespace-pre-wrap break-words text-xs leading-relaxed text-[var(--text-primary)]">
          {highlightExcerptText(block.text, excerpt)}
        </p>
      );
  }
}

export function CitationPreviewModal({ citation, onClose }: CitationPreviewModalProps) {
  const { t } = useTranslation();
  if (!citation) return null;

  const isFullContext = citation.rerankScore >= 0.9999;
  const pct = Math.max(1, Math.min(99, Math.round(citation.rerankScore * 100)));
  const blocks = parseMarkdownBlocks(citation.parentContent);

  return (
    <Modal
      open={Boolean(citation)}
      onClose={onClose}
      closeLabel={t("common.close")}
      title={t("chat.rag.previewModalTitle")}
      maxWidthClass="max-w-3xl"
    >
      <div className="space-y-4">
        {/* Source Metadata Header Card */}
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 px-3.5 py-2.5">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <span className="rounded-md bg-[var(--accent)]/15 px-2 py-0.5 font-mono text-xs font-semibold text-[var(--accent)]">
              [S{citation.citationIndex}]
            </span>
            <RagDocKindIcon kind={citation.docKind} className="h-4 w-4 shrink-0" />
            <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
              {citation.fileName}
            </span>
            {citation.sourceLabel && (
              <Badge className="font-medium">{citation.sourceLabel}</Badge>
            )}
            {citation.locatorLabel && (
              <Badge>{citation.locatorLabel}</Badge>
            )}
            <Badge className="border-emerald-500/35 bg-emerald-500/12 text-emerald-700 dark:text-emerald-300">
              {isFullContext
                ? t("chat.rag.citationFullContext")
                : t("chat.rag.citationConfidence", { score: pct })}
            </Badge>
          </div>
          <CopyButton text={citation.parentContent} size="sm" />
        </div>

        {citation.sectionPath && (
          <div className="flex items-center gap-2 px-1 text-xs text-[var(--text-muted)]">
            <Layers className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
            <span className="font-medium">{t("chat.rag.previewSection")}:</span>
            <span className="truncate font-mono text-[var(--text-secondary)]">
              {citation.sectionPath}
            </span>
          </div>
        )}

        {/* Matched Child Excerpt Callout */}
        {citation.excerpt && citation.excerpt.trim() !== citation.parentContent.trim() && (
          <div className="rounded-xl border border-[var(--accent)]/35 bg-[var(--accent-soft)]/35 p-3">
            <div className="mb-1 flex items-center gap-1.5 text-[11px] font-semibold text-[var(--accent)]">
              <CheckCircle2 className="h-3.5 w-3.5" />
              <span>{t("chat.rag.previewMatchedExcerpt")}</span>
            </div>
            <p className="whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-[var(--text-primary)]">
              {citation.excerpt}
            </p>
          </div>
        )}

        {/* Full Parent Block Context */}
        <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4">
          <div className="mb-2.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            {t("chat.rag.previewParentContext")}
          </div>
          <div className="max-h-[46vh] space-y-2 overflow-y-auto pr-1">
            {blocks.map((b, idx) => renderParentBlock(b, idx, citation.excerpt))}
          </div>
        </div>
      </div>
    </Modal>
  );
}
