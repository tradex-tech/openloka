import { useTranslation } from "react-i18next";
import {
  AlertCircle,
  CheckCircle2,
  Clock,
  Loader2,
  Share2,
  Trash2,
  Trophy,
  XCircle,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { formatDurationMs } from "@/core/components/format";
import type { ArenaEntry, ArenaRun } from "@/core/types/ipc";
import { CodeBlock } from "@/features/chat/CodeBlock";
import { ThinkingBlock } from "@/features/chat/ThinkingBlock";
import { parseInlineTokens, parseMarkdownBlocks } from "@/features/chat/markdown";

interface ArenaComparisonBoardProps {
  run: ArenaRun;
  isRunning: boolean;
  onSetWinner: (modelId: string | null) => void;
  onExportScorecard: () => void;
  onDeleteRun: () => void;
  onEditSetup: () => void;
}

function formatTps(v: number | null): string {
  return v !== null && Number.isFinite(v) && v > 0 ? `${v.toFixed(1)} t/s` : "—";
}

function formatMem(v: number | null): string {
  return v !== null && v > 0 ? `${v} MiB` : "—";
}

function EntryStatusIcon({ status }: { status: ArenaEntry["status"] }) {
  switch (status) {
    case "loading":
    case "generating":
      return <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--accent)]" />;
    case "done":
      return <CheckCircle2 className="h-3.5 w-3.5 text-[var(--accent-emerald)]" />;
    case "error":
      return <AlertCircle className="h-3.5 w-3.5 text-[var(--accent-red)]" />;
    case "cancelled":
      return <XCircle className="h-3.5 w-3.5 text-[var(--text-muted)]" />;
    default:
      return <Clock className="h-3.5 w-3.5 text-[var(--text-muted)]" />;
  }
}

function renderInlineText(text: string) {
  return parseInlineTokens(text).map((tok, i) => {
    switch (tok.type) {
      case "code":
        return (
          <code
            key={i}
            className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1 py-0.5 font-mono text-[0.9em] text-[var(--accent)]"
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
        return tok.value;
    }
  });
}

function RenderMarkdown({ text }: { text: string }) {
  const blocks = parseMarkdownBlocks(text);
  return (
    <div className="space-y-2 text-xs leading-relaxed text-[var(--text-secondary)]">
      {blocks.map((block, idx) => {
        if (block.type === "code") {
          return <CodeBlock key={idx} language={block.language} code={block.code} />;
        }
        if (block.type === "heading") {
          return (
            <p key={idx} className="font-semibold text-[var(--text-primary)]">
              {renderInlineText(block.text)}
            </p>
          );
        }
        if (block.type === "list") {
          return (
            <ul key={idx} className="list-disc space-y-1 pl-4">
              {block.items.map((item, i) => (
                <li key={i}>{renderInlineText(item)}</li>
              ))}
            </ul>
          );
        }
        if (block.type === "blockquote") {
          return (
            <blockquote
              key={idx}
              className="border-l-2 border-[var(--border-strong)] pl-3 text-[var(--text-muted)]"
            >
              {block.lines.map((line, i) => (
                <span key={i} className="block">
                  {renderInlineText(line)}
                </span>
              ))}
            </blockquote>
          );
        }
        if (block.type === "hr") {
          return <hr key={idx} className="border-[var(--border-subtle)]" />;
        }
        if (block.type === "table") {
          return (
            <div key={idx} className="overflow-x-auto">
              <table className="w-full border-collapse text-[11px]">
                <thead>
                  <tr className="border-b border-[var(--border-subtle)]">
                    {block.headers.map((h, i) => (
                      <th key={i} className="px-2 py-1 text-left font-medium text-[var(--text-primary)]">
                        {renderInlineText(h)}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                  {block.rows.map((row, ri) => (
                    <tr key={ri}>
                      {row.map((cell, ci) => (
                        <td key={ci} className="px-2 py-1">
                          {renderInlineText(cell)}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          );
        }
        return (
          <p key={idx} className="whitespace-pre-wrap">
            {renderInlineText(block.text)}
          </p>
        );
      })}
    </div>
  );
}

export function ArenaComparisonBoard({
  run,
  isRunning,
  onSetWinner,
  onExportScorecard,
  onDeleteRun,
  onEditSetup,
}: ArenaComparisonBoardProps) {
  const { t } = useTranslation();

  const doneEntries = run.entries.filter((e) => e.status === "done");
  const maxDecode = doneEntries.reduce(
    (acc, e) => Math.max(acc, e.decodeTokensPerSec ?? 0),
    0,
  );
  const minTtft = doneEntries.reduce((acc, e) => {
    if (e.ttftMs === null || e.ttftMs <= 0) return acc;
    return acc === null ? e.ttftMs : Math.min(acc, e.ttftMs);
  }, null as number | null);

  const hw = run.hardwareSummary;
  const hwPill = `${hw.gpuName} · ${hw.gpuVramGb.toFixed(1)} GB ${hw.gpuIsIntegrated ? "UMA" : "VRAM"} · ${hw.ramTotalGb} GB RAM`;

  return (
    <div className="space-y-4">
      <Card className="space-y-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1 space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <Badge>{hwPill}</Badge>
              <Badge className="font-mono">
                max_tokens={run.maxTokens} · {t(`arena.thinkingOpt.${run.thinkingBudget}`)}
              </Badge>
            </div>
            <p className="text-sm font-medium leading-snug text-[var(--text-primary)]">
              {run.prompt}
            </p>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <Button variant="ghost" size="sm" onClick={onEditSetup} disabled={isRunning}>
              {t("arena.editSetup")}
            </Button>
            <Button
              variant="primary"
              size="sm"
              onClick={onExportScorecard}
              disabled={doneEntries.length === 0}
              title={doneEntries.length === 0 ? t("arena.needDoneEntry") : undefined}
            >
              <Share2 className="h-3.5 w-3.5" />
              {t("arena.exportScorecard")}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={onDeleteRun}
              disabled={isRunning}
              aria-label={t("arena.deleteRun")}
            >
              <Trash2 className="h-3.5 w-3.5" />
            </Button>
          </div>
        </div>
      </Card>

      {/* Metrics comparison table */}
      <Card className="overflow-hidden p-0!">
        <div className="border-b border-[var(--border-subtle)] px-4 py-2.5 text-xs font-semibold text-[var(--text-primary)]">
          {t("arena.tableTitle")}
        </div>
            <div className="overflow-x-auto">
          <table className="w-full min-w-[780px] border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 text-[11px] font-medium whitespace-nowrap text-[var(--text-muted)]">
                <th className="px-4 py-2">{t("arena.colModel")}</th>
                <th className="px-2.5 py-2">{t("arena.colStatus")}</th>
                <th className="px-2.5 py-2 text-right">{t("arena.colLoad")}</th>
                <th className="px-2.5 py-2 text-right">{t("arena.colTtft")}</th>
                <th className="px-2.5 py-2 text-right">{t("arena.colPrefill")}</th>
                <th className="w-[180px] px-2.5 py-2">{t("arena.colDecode")}</th>
                <th className="px-2.5 py-2 text-right">{t("arena.colVram")}</th>
                <th className="px-4 py-2 text-right">{t("arena.colRam")}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {run.entries.map((entry) => {
                const isWinner = run.winnerModelId === entry.modelId;
                const isFastest =
                  entry.status === "done" &&
                  maxDecode > 0 &&
                  entry.decodeTokensPerSec !== null &&
                  Math.abs(entry.decodeTokensPerSec - maxDecode) < 0.05;
                const isLowestTtft =
                  entry.status === "done" &&
                  minTtft !== null &&
                  entry.ttftMs !== null &&
                  entry.ttftMs === minTtft;
                const pct =
                  maxDecode > 0 && entry.decodeTokensPerSec !== null
                    ? Math.round((entry.decodeTokensPerSec / maxDecode) * 100)
                    : 0;
                return (
                  <tr
                    key={entry.id}
                    className={isWinner ? "bg-emerald-500/6" : "hover:bg-[var(--bg-muted)]/30"}
                  >
                    <td className="px-4 py-2.5">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="whitespace-nowrap font-semibold text-[var(--text-primary)]">
                          {entry.modelName}
                        </span>
                        <Badge className="shrink-0 whitespace-nowrap font-mono text-[10px]">
                          {entry.quant}
                        </Badge>
                        {isWinner && (
                          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-emerald-500/35 bg-emerald-500/12 px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent-emerald)]">
                            <Trophy className="h-2.5 w-2.5 shrink-0" />
                            {t("arena.winnerBadge")}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5">
                      <span className="inline-flex items-center gap-1.5 whitespace-nowrap text-[var(--text-secondary)]">
                        <EntryStatusIcon status={entry.status} />
                        {t(`arena.status.${entry.status}`)}
                      </span>
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5 text-right font-mono tabular-nums text-[var(--text-secondary)]">
                      {entry.loadTimeMs !== null ? formatDurationMs(entry.loadTimeMs) : "—"}
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5 text-right font-mono tabular-nums">
                      <span className={isLowestTtft ? "font-semibold text-[var(--accent-emerald)]" : "text-[var(--text-secondary)]"}>
                        {entry.ttftMs !== null ? formatDurationMs(entry.ttftMs) : "—"}
                      </span>
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5 text-right font-mono tabular-nums text-[var(--text-secondary)]">
                      {formatTps(entry.promptTokensPerSec)}
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5">
                      <div className="flex items-center gap-2">
                        <div className="h-2 flex-1 overflow-hidden rounded-full bg-[var(--bg-muted)]">
                          <div
                            className="h-full rounded-full transition-all duration-300"
                            style={{
                              width: `${pct > 0 ? Math.max(4, pct) : 0}%`,
                              backgroundColor: isFastest
                                ? "var(--accent-emerald)"
                                : "var(--accent-sky)",
                            }}
                          />
                        </div>
                        <span
                          className={`w-[62px] shrink-0 whitespace-nowrap text-right font-mono tabular-nums ${
                            isFastest
                              ? "font-semibold text-[var(--accent-emerald)]"
                              : "text-[var(--text-primary)]"
                          }`}
                        >
                          {formatTps(entry.decodeTokensPerSec)}
                        </span>
                      </div>
                    </td>
                    <td className="whitespace-nowrap px-2.5 py-2.5 text-right font-mono tabular-nums text-[var(--text-secondary)]">
                      {formatMem(entry.peakVramMb)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-right font-mono tabular-nums text-[var(--text-secondary)]">
                      {formatMem(entry.peakRamMb)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </Card>

      {/* Side-by-side response cards */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        {run.entries.map((entry) => {
          const isWinner = run.winnerModelId === entry.modelId;
          const isFastest =
            entry.status === "done" &&
            maxDecode > 0 &&
            entry.decodeTokensPerSec !== null &&
            Math.abs(entry.decodeTokensPerSec - maxDecode) < 0.05;
          return (
            <Card
              key={entry.id}
              className={`flex min-w-0 flex-col gap-3 ${
                isWinner ? "border-emerald-500/45 bg-emerald-500/4" : ""
              }`}
            >
              <div className="flex items-start justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <h4 className="truncate text-sm font-semibold text-[var(--text-primary)]">
                      {entry.modelName}
                    </h4>
                    <Badge className="font-mono text-[10px]">{entry.quant}</Badge>
                    {isFastest && (
                      <Badge className="border-emerald-500/35 bg-emerald-500/12 text-[10px] text-[var(--accent-emerald)]">
                        {t("arena.fastestTag")}
                      </Badge>
                    )}
                  </div>
                  <div className="mt-1 flex items-center gap-1.5 text-[11px] text-[var(--text-muted)]">
                    <EntryStatusIcon status={entry.status} />
                    <span>{t(`arena.status.${entry.status}`)}</span>
                    {entry.backend && <span>· {entry.backend}</span>}
                  </div>
                </div>
                {entry.status === "done" && (
                  <Button
                    variant={isWinner ? "primary" : "secondary"}
                    size="sm"
                    onClick={() => onSetWinner(isWinner ? null : entry.modelId)}
                    className="shrink-0"
                  >
                    <Trophy className="h-3.5 w-3.5" />
                    {isWinner ? t("arena.winnerBadge") : t("arena.markWinner")}
                  </Button>
                )}
              </div>

              <div className="min-h-[160px] flex-1 overflow-auto">
                {entry.thinkingText && (
                  <ThinkingBlock
                    thinking={entry.thinkingText}
                    streaming={entry.status === "generating"}
                  />
                )}
                {entry.status === "error" && entry.errorMessage ? (
                  <div className="rounded-xl border border-red-500/30 bg-red-500/8 p-3 text-xs text-[var(--accent-red)]">
                    {entry.errorMessage}
                  </div>
                ) : entry.outputText ? (
                  <RenderMarkdown text={entry.outputText} />
                ) : entry.status === "pending" || entry.status === "loading" ? (
                  <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                    {t("arena.waitingInQueue")}
                  </p>
                ) : (
                  <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                    {t("arena.noOutput")}
                  </p>
                )}
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2 font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                <span>
                  {formatTps(entry.decodeTokensPerSec)} ·{" "}
                  {entry.ttftMs !== null ? `TTFT ${formatDurationMs(entry.ttftMs)}` : "TTFT —"}
                </span>
                <span>
                  {entry.completionTokens !== null ? `${entry.completionTokens} tok` : "—"}
                </span>
              </div>
            </Card>
          );
        })}
      </div>
    </div>
  );
}
