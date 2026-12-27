import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Check,
  Copy,
  Download,
  Loader2,
  ScanText,
  ShieldCheck,
  X,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import type { OcrResult } from "@/core/types/ipc";

interface OcrSidePanelProps {
  result: OcrResult | null;
  loading: boolean;
  highlightIndex: number | null;
  onRunOcr: () => void;
  onHighlightChange: (idx: number | null) => void;
  onClose: () => void;
}

export function OcrSidePanel({
  result,
  loading,
  highlightIndex,
  onRunOcr,
  onHighlightChange,
  onClose,
}: OcrSidePanelProps) {
  const { t } = useTranslation();
  const [copiedAll, setCopiedAll] = useState(false);
  const [copiedIdx, setCopiedIdx] = useState<number | null>(null);

  const handleCopyAll = async () => {
    if (!result?.fullText) return;
    await navigator.clipboard.writeText(result.fullText);
    setCopiedAll(true);
    window.setTimeout(() => setCopiedAll(false), 1600);
  };

  const handleCopyLine = async (idx: number, text: string) => {
    await navigator.clipboard.writeText(text);
    setCopiedIdx(idx);
    window.setTimeout(() => setCopiedIdx(null), 1400);
  };

  const handleExportTxt = () => {
    if (!result?.fullText) return;
    const blob = new Blob([result.fullText], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "ocr-extracted.txt";
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <aside className="bento-card flex w-[228px] shrink-0 self-center max-h-full flex-col gap-3 overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="text-xs font-semibold text-[var(--text-primary)]">
          {t("studio.tools.ocr")}
        </span>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-full p-1 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="flex items-start gap-1.5 rounded-lg border border-emerald-500/20 bg-emerald-500/8 px-2 py-1.5 text-[10px] leading-snug text-[var(--text-secondary)]">
        <ShieldCheck className="mt-0.5 h-3 w-3 shrink-0 text-[var(--accent-emerald)]" />
        <span>{t("studio.ocr.offlineHint")}</span>
      </div>

      <Button
        variant="primary"
        size="sm"
        disabled={loading}
        onClick={onRunOcr}
        className="w-full justify-center"
      >
        {loading ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
        ) : (
          <ScanText className="h-3.5 w-3.5" />
        )}
        <span>{loading ? t("studio.ocr.running") : t("studio.ocr.extract")}</span>
      </Button>

      {result ? (
        <>
          <div className="flex items-center justify-between text-[10px] tabular-nums text-[var(--text-muted)]">
            <span>{t("studio.ocr.lineCount", { count: result.blocks.length })}</span>
            <span>{result.elapsedMs} ms</span>
          </div>

          {result.blocks.length === 0 ? (
            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-3 text-center text-[11px] text-[var(--text-muted)]">
              {t("studio.ocr.noTextFound")}
            </div>
          ) : (
            <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto pr-0.5">
              {result.blocks.map((block, idx) => {
                const active = highlightIndex === idx;
                return (
                  <div
                    key={`${idx}-${block.bbox[0]}-${block.bbox[1]}`}
                    onMouseEnter={() => onHighlightChange(idx)}
                    onMouseLeave={() => onHighlightChange(null)}
                    onClick={() => onHighlightChange(active ? null : idx)}
                    className={`group flex items-start justify-between gap-1.5 rounded-lg border px-2 py-1.5 transition cursor-pointer ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]/60 text-[var(--text-primary)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]/60"
                    }`}
                  >
                    <span className="min-w-0 flex-1 break-words text-[11px] leading-snug select-text">
                      {block.text}
                    </span>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleCopyLine(idx, block.text);
                      }}
                      title={t("studio.ocr.copyLine")}
                      aria-label={t("studio.ocr.copyLine")}
                      className="shrink-0 rounded p-0.5 text-[var(--text-muted)] opacity-70 transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] hover:opacity-100 cursor-pointer"
                    >
                      {copiedIdx === idx ? (
                        <Check className="h-3 w-3 text-[var(--accent-emerald)]" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {result.blocks.length > 0 && (
            <div className="grid grid-cols-2 gap-1.5 pt-0.5">
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void handleCopyAll()}
                className="justify-center px-2"
              >
                {copiedAll ? (
                  <Check className="h-3 w-3 text-[var(--accent-emerald)]" />
                ) : (
                  <Copy className="h-3 w-3" />
                )}
                <span>{copiedAll ? t("common.copied") : t("studio.ocr.copyAll")}</span>
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void handleExportTxt()}
                className="justify-center px-2"
              >
                <Download className="h-3 w-3" />
                <span>{t("studio.ocr.exportTxt")}</span>
              </Button>
            </div>
          )}
        </>
      ) : (
        <p className="text-[10px] leading-relaxed text-[var(--text-muted)]">
          {t("studio.ocr.downloadNote")}
        </p>
      )}
    </aside>
  );
}
