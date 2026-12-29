import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Check, ChevronDown, ChevronRight, Copy, RotateCcw, Trash2, Wrench } from "lucide-react";
import type {
  ChatImageAttachment,
  ChatMetrics,
  McpToolCallRecord,
  MessageRole,
  RagCitation,
} from "@/core/types/ipc";
import { CodeBlock } from "./CodeBlock";
import { PerfBadge } from "./PerfBadge";
import { CitationChipsBar } from "./rag/CitationChipsBar";
import { ThinkingBlock } from "./ThinkingBlock";
import { parseInlineTokens, parseMarkdownBlocks, type MarkdownBlock } from "./markdown";

interface MessageBubbleProps {
  role: MessageRole;
  content: string;
  thinkingContent?: string | null;
  metrics?: ChatMetrics | null;
  attachments?: ChatImageAttachment[];
  citations?: RagCitation[];
  onSelectCitation?: (citation: RagCitation) => void;
  toolEvents?: McpToolCallRecord[];
  streaming?: boolean;
  canRegenerate?: boolean;
  onRegenerate?: () => void;
  onDelete?: () => void;
}

function renderTextWithCitationRefs(
  text: string,
  citations?: RagCitation[],
  onSelectCitation?: (c: RagCitation) => void,
): ReactNode {
  if (!citations || citations.length === 0 || !onSelectCitation || !text.includes("[S")) {
    return text;
  }
  const parts = text.split(/(\[S\d+\])/g);
  return parts.map((part, idx) => {
    const match = /^\[S(\d+)\]$/.exec(part);
    if (!match) return part;
    const num = Number(match[1]);
    const found = citations.find((c) => c.citationIndex === num);
    if (!found) return part;
    return (
      <button
        key={idx}
        type="button"
        onClick={() => onSelectCitation(found)}
        title={`${found.fileName}${found.locatorLabel ? ` · ${found.locatorLabel}` : ""}`}
        className="mx-0.5 inline-flex items-center rounded-md border border-[var(--accent)]/35 bg-[var(--accent)]/12 px-1.5 py-0.2 font-mono text-[0.78em] font-semibold text-[var(--accent)] transition hover:bg-[var(--accent)]/25 cursor-pointer align-baseline"
      >
        S{num}
      </button>
    );
  });
}

function renderInline(
  text: string,
  citations?: RagCitation[],
  onSelectCitation?: (c: RagCitation) => void,
): ReactNode[] {
  return parseInlineTokens(text).map((tok, i) => {
    switch (tok.type) {
      case "code":
        return (
          <code
            key={i}
            className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1.5 py-0.5 font-mono text-[0.85em] text-[var(--accent)]"
          >
            {tok.value}
          </code>
        );
      case "bold":
        return (
          <strong key={i} className="font-semibold text-[var(--text-primary)]">
            {tok.value}
          </strong>
        );
      case "italic":
        return (
          <em key={i} className="italic">
            {tok.value}
          </em>
        );
      case "link":
        return (
          <a
            key={i}
            href={tok.href}
            target="_blank"
            rel="noreferrer"
            className="underline decoration-[var(--accent)]/60 underline-offset-2 hover:text-[var(--accent)]"
          >
            {tok.label}
          </a>
        );
      default:
        return renderTextWithCitationRefs(tok.value, citations, onSelectCitation);
    }
  });
}

function renderBlock(
  block: MarkdownBlock,
  idx: number,
  citations?: RagCitation[],
  onSelectCitation?: (c: RagCitation) => void,
): ReactNode {
  switch (block.type) {
    case "code":
      return <CodeBlock key={idx} language={block.language} code={block.code} />;
    case "heading":
      if (block.level === 1) {
        return (
          <h1 key={idx} className="mt-3 text-lg font-semibold leading-snug tracking-tight">
            {renderInline(block.text)}
          </h1>
        );
      }
      if (block.level === 2) {
        return (
          <h2 key={idx} className="mt-3 text-base font-semibold leading-snug tracking-tight">
            {renderInline(block.text)}
          </h2>
        );
      }
      return (
        <h3 key={idx} className="mt-2 text-sm font-semibold leading-snug">
          {renderInline(block.text)}
        </h3>
      );
    case "hr":
      return <hr key={idx} className="my-3 border-[var(--border-subtle)]" />;
    case "blockquote":
      return (
        <blockquote
          key={idx}
          className="my-2 border-l-2 border-[var(--accent)]/50 pl-3.5 text-[var(--text-secondary)] italic"
        >
          {block.lines.map((l, j) => (
            <div key={j}>{renderInline(l)}</div>
          ))}
        </blockquote>
      );
    case "list":
      return block.ordered ? (
        <ol key={idx} className="my-2 list-decimal space-y-1 pl-5">
          {block.items.map((item, j) => (
            <li key={j}>{renderInline(item, citations, onSelectCitation)}</li>
          ))}
        </ol>
      ) : (
        <ul key={idx} className="my-2 list-disc space-y-1 pl-5">
          {block.items.map((item, j) => (
            <li key={j}>{renderInline(item, citations, onSelectCitation)}</li>
          ))}
        </ul>
      );
    case "table":
      return (
        <div
          key={idx}
          className="my-3 overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
        >
          <table className="w-full border-collapse text-xs">
            <thead className="bg-[var(--bg-muted)]">
              <tr>
                {block.headers.map((h, j) => (
                  <th
                    key={j}
                    className="border-b border-[var(--border-subtle)] px-3 py-2 text-left font-semibold text-[var(--text-primary)]"
                  >
                    {renderInline(h)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, r) => (
                <tr key={r} className="border-b border-[var(--border-subtle)] last:border-b-0">
                  {row.map((cell, c) => (
                    <td key={c} className="px-3 py-2 text-[var(--text-secondary)]">
                      {renderInline(cell)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    case "paragraph":
      return (
        <p key={idx} className="whitespace-pre-wrap break-words">
          {renderInline(block.text, citations, onSelectCitation)}
        </p>
      );
  }
}

function ToolEventPill({ record }: { record: McpToolCallRecord }) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(false);
  const badgeColor = !record.approved
    ? "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300"
    : record.isError
      ? "border-red-500/30 bg-red-500/10 text-red-700 dark:text-red-300"
      : "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300";
  const statusLabel = !record.approved
    ? t("chat.mcpToolDenied")
    : record.isError
      ? t("chat.mcpToolError")
      : t("chat.mcpToolOk");

  return (
    <div className="mb-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs">
      <button
        type="button"
        onClick={() => setExpanded((v) => !v)}
        className="flex w-full items-center justify-between gap-2 px-3 py-1.5 text-left cursor-pointer hover:bg-[var(--bg-muted)]/60 rounded-xl"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          {expanded ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          )}
          <Wrench className="h-3 w-3 shrink-0 text-[var(--accent)]" />
          <span className="truncate text-[var(--text-muted)]">{record.serverName} /</span>
          <span className="truncate font-mono font-medium text-[var(--text-primary)]">
            {record.toolName}
          </span>
        </div>
        <span className={`shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-medium ${badgeColor}`}>
          {statusLabel}
        </span>
      </button>
      {expanded && (
        <div className="space-y-1.5 border-t border-[var(--border-subtle)] px-3 py-2 font-mono text-[11px]">
          <div className="text-[var(--text-muted)]">{t("chat.mcpToolArgs")}</div>
          <pre className="max-h-24 overflow-auto rounded-lg bg-[var(--bg-canvas)] p-2 text-[var(--text-secondary)]">
            {record.argumentsJson}
          </pre>
          <div className="text-[var(--text-muted)]">{t("chat.mcpToolResult")}</div>
          <pre className="max-h-32 overflow-auto rounded-lg bg-[var(--bg-canvas)] p-2 text-[var(--text-primary)] whitespace-pre-wrap break-words">
            {record.resultText}
          </pre>
        </div>
      )}
    </div>
  );
}

export function MessageBubble({
  role,
  content,
  thinkingContent,
  metrics,
  attachments,
  citations,
  onSelectCitation,
  toolEvents,
  streaming = false,
  canRegenerate = false,
  onRegenerate,
  onDelete,
}: MessageBubbleProps) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const isUser = role === "user";
  const blocks = isUser ? [] : parseMarkdownBlocks(content);

  const handleCopy = () => {
    void navigator.clipboard?.writeText(content);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1200);
  };

  if (isUser) {
    return (
      <div className="group flex flex-col items-end">
        {attachments && attachments.length > 0 && (
          <div className="mb-1.5 flex max-w-[82%] flex-wrap justify-end gap-1.5">
            {attachments.map((att, i) => (
              <img
                key={i}
                src={att.dataUrl}
                alt={att.name ?? `attachment-${i + 1}`}
                className="h-24 w-24 rounded-xl border border-[var(--border-subtle)] object-cover bg-[var(--bg-surface)]"
              />
            ))}
          </div>
        )}
        {content && (
          <div className="max-w-[82%] rounded-2xl rounded-tr-sm border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-4 py-2.5 text-sm leading-relaxed text-[var(--text-primary)] whitespace-pre-wrap break-words">
            {content}
          </div>
        )}
        {!streaming && (
          <div className="mt-1 flex items-center gap-1 opacity-0 transition group-hover:opacity-100">
            <button
              type="button"
              onClick={handleCopy}
              title={copied ? t("common.copied") : t("common.copy")}
              className="flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {copied ? (
                <Check className="h-3 w-3 text-emerald-500" />
              ) : (
                <Copy className="h-3 w-3" />
              )}
              <span>{copied ? t("common.copied") : t("common.copy")}</span>
            </button>
            {onDelete && (
              <button
                type="button"
                onClick={onDelete}
                aria-label={t("common.delete")}
                className="flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-red-500/10 hover:text-red-500 cursor-pointer"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            )}
          </div>
        )}
      </div>
    );
  }

  /* Frameless Editorial Assistant Reply */
  return (
    <div className="group flex w-full flex-col items-start">
      <div className="w-full text-[14.5px] leading-relaxed text-[var(--text-primary)]">
        {toolEvents && toolEvents.length > 0 && (
          <div className="mb-1.5">
            {toolEvents.map((ev, i) => (
              <ToolEventPill key={`${ev.serverName}-${ev.toolName}-${i}`} record={ev} />
            ))}
          </div>
        )}
        {thinkingContent && (
          <ThinkingBlock thinking={thinkingContent} streaming={streaming && !content} />
        )}

        <div className="space-y-2.5">
          {blocks.map((b, idx) => renderBlock(b, idx, citations, onSelectCitation))}
          {streaming && (
            <span className="inline-block h-4 w-1.5 rounded-xs animate-pulse bg-[var(--accent)] align-middle" />
          )}
        </div>

        {citations && citations.length > 0 && !streaming && onSelectCitation && (
          <CitationChipsBar citations={citations} onSelect={onSelectCitation} />
        )}

        {metrics && !streaming && <PerfBadge metrics={metrics} />}
      </div>

      {!streaming && (
        <div className="mt-1.5 flex items-center gap-1 opacity-0 transition group-hover:opacity-100">
          <button
            type="button"
            onClick={handleCopy}
            title={copied ? t("common.copied") : t("common.copy")}
            className="flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            {copied ? (
              <Check className="h-3 w-3 text-emerald-500" />
            ) : (
              <Copy className="h-3 w-3" />
            )}
            <span>{copied ? t("common.copied") : t("common.copy")}</span>
          </button>
          {canRegenerate && onRegenerate && (
            <button
              type="button"
              onClick={onRegenerate}
              className="flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <RotateCcw className="h-3 w-3" />
              <span>{t("chat.regenerate")}</span>
            </button>
          )}
          {onDelete && (
            <button
              type="button"
              onClick={onDelete}
              aria-label={t("common.delete")}
              className="flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] text-[var(--text-muted)] hover:bg-red-500/10 hover:text-red-500 cursor-pointer"
            >
              <Trash2 className="h-3 w-3" />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
