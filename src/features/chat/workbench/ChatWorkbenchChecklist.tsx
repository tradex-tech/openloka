import { useTranslation } from "react-i18next";
import { ArrowRight, Check, Loader2 } from "lucide-react";
import type { EngineRecord, ScanSummary } from "@/core/types/ipc";
import { buildRecommendedSpecs } from "./workbenchHelpers";

interface ChatWorkbenchChecklistProps {
  activeEngine: EngineRecord | null;
  gpuBudgetBytes: number;
  ramTotalBytes: number;
  scanning: boolean;
  lastScanSummary: ScanSummary | null;
  onScanExternal: () => void;
  onNavigate?: (id: "models" | "hardware") => void;
}

export function ChatWorkbenchChecklist({
  activeEngine,
  gpuBudgetBytes,
  ramTotalBytes,
  scanning,
  lastScanSummary,
  onScanExternal,
  onNavigate,
}: ChatWorkbenchChecklistProps) {
  const { t } = useTranslation();
  const recommendedSpecs = buildRecommendedSpecs(gpuBudgetBytes, ramTotalBytes);

  return (
    <div className="divide-y divide-[var(--border-subtle)]">
      <div className="px-4 py-2 text-[11px] font-semibold text-[var(--text-secondary)]">
        {t("workbench.firstRunTitle")}
      </div>

      {/* Step 1: Engine */}
      <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs">
        <div className="flex min-w-0 items-start gap-2.5">
          <span
            className={`mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
              activeEngine
                ? "border-emerald-500/40 bg-emerald-500/15 text-[var(--accent-emerald)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-muted)] font-mono text-[10px] text-[var(--text-muted)]"
            }`}
          >
            {activeEngine ? <Check className="h-2.5 w-2.5" /> : "1"}
          </span>
          <div className="min-w-0">
            <div className="font-medium text-[var(--text-primary)]">
              {t("workbench.stepEngineTitle")}
            </div>
            <div className="mt-0.5 font-mono text-[11px] text-[var(--text-muted)]">
              {activeEngine
                ? `${activeEngine.kind} ${activeEngine.version} · ${activeEngine.backend}`
                : t("workbench.stepEngineMissing")}
            </div>
          </div>
        </div>
        {!activeEngine && onNavigate && (
          <button
            type="button"
            onClick={() => onNavigate("hardware")}
            className="shrink-0 rounded-md bg-[var(--cta)] px-2.5 py-1 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] cursor-pointer"
          >
            {t("workbench.installEngineBtn")}
          </button>
        )}
      </div>

      {/* Step 2: Zero-copy scan */}
      <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs">
        <div className="flex min-w-0 items-start gap-2.5">
          <span className="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] font-mono text-[10px] text-[var(--text-muted)]">
            2
          </span>
          <div className="min-w-0">
            <div className="font-medium text-[var(--text-primary)]">
              {t("workbench.stepScanTitle")}
            </div>
            <div className="mt-0.5 text-[11px] text-[var(--text-muted)]">
              {lastScanSummary
                ? t("workbench.scanDone", { count: lastScanSummary.models.length })
                : t("workbench.stepScanDesc")}
            </div>
          </div>
        </div>
        <button
          type="button"
          disabled={scanning}
          onClick={onScanExternal}
          className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-muted)] cursor-pointer disabled:opacity-40"
        >
          {scanning && <Loader2 className="h-3 w-3 animate-spin" />}
          {t("workbench.scanExternalBtn")}
        </button>
      </div>

      {/* Step 3: Recommended specs for this hardware */}
      <div className="px-4 py-3 text-xs">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex min-w-0 items-start gap-2.5">
            <span className="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] font-mono text-[10px] text-[var(--text-muted)]">
              3
            </span>
            <div className="min-w-0">
              <div className="font-medium text-[var(--text-primary)]">
                {t("workbench.stepSpecTitle")}
              </div>
              <div className="mt-1.5 space-y-1">
                {recommendedSpecs.map((spec) => (
                  <div
                    key={spec.label}
                    className="flex flex-wrap items-baseline gap-2 text-[11px]"
                  >
                    <span className="font-mono tabular-nums text-[var(--text-primary)]">
                      {spec.label}
                    </span>
                    <span className="text-[var(--text-muted)]">{t(spec.noteKey)}</span>
                  </div>
                ))}
              </div>
            </div>
          </div>
          {onNavigate && (
            <button
              type="button"
              onClick={() => onNavigate("models")}
              className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-muted)] cursor-pointer"
            >
              {t("workbench.goPreflightBtn")}
              <ArrowRight className="h-3 w-3" />
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
