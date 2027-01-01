import { useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowRight,
  BookOpen,
  Cpu,
  FolderSearch,
  Loader2,
  SlidersHorizontal,
} from "lucide-react";
import { formatGiB, GIB } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { ChatWorkbenchChecklist } from "./ChatWorkbenchChecklist";
import { PLACEMENT_LABEL_KEY, predictPlacementKey } from "./workbenchHelpers";
import { useWorkbenchStore } from "./useWorkbenchStore";

interface ChatWorkbenchSheetProps {
  ragReadyDocCount: number;
  onOpenKnowledgeDrawer: () => void;
  onOpenLauncher: () => void;
  onNavigate?: (id: "models" | "hardware") => void;
}

const MAX_READY_MODELS = 4;

export function ChatWorkbenchSheet({
  ragReadyDocCount,
  onOpenKnowledgeDrawer,
  onOpenLauncher,
  onNavigate,
}: ChatWorkbenchSheetProps) {
  const { t } = useTranslation();
  const status = useRuntimeStore((s) => s.status);
  const lanes = useRuntimeStore((s) => s.lanes);
  const starting = useRuntimeStore((s) => s.starting);
  const engineBootstrapPercent = useRuntimeStore((s) => s.engineBootstrapPercent);
  const selectedModelId = useRuntimeStore((s) => s.selectedModelId);
  const runtimeError = useRuntimeStore((s) => s.error);
  const runtimeErrorDetail = useRuntimeStore((s) => s.errorDetail);
  const startModel = useRuntimeStore((s) => s.startModel);
  const setSelectedModelId = useRuntimeStore((s) => s.setSelectedModelId);

  const models = useWorkbenchStore((s) => s.models);
  const engines = useWorkbenchStore((s) => s.engines);
  const scanning = useWorkbenchStore((s) => s.scanning);
  const lastScanSummary = useWorkbenchStore((s) => s.lastScanSummary);
  const refresh = useWorkbenchStore((s) => s.refresh);
  const scanExternal = useWorkbenchStore((s) => s.scanExternal);

  useEffect(() => {
    void refresh();
    if (!isTauriRuntime()) return undefined;
    let unlistenModels: (() => void) | undefined;
    let unlistenEngines: (() => void) | undefined;
    void tauriClient
      .listen("hub://models-updated", () => {
        void refresh();
      })
      .then((fn) => {
        unlistenModels = fn;
      })
      .catch(() => {});
    void tauriClient
      .listen("engine://updated", () => {
        void refresh();
      })
      .then((fn) => {
        unlistenEngines = fn;
      })
      .catch(() => {});
    return () => {
      unlistenModels?.();
      unlistenEngines?.();
    };
  }, [refresh]);

  const sortedModels = useMemo(() => {
    return [...models]
      .sort((a, b) => {
        const aTime = a.lastUsedAt ?? 0;
        const bTime = b.lastUsedAt ?? 0;
        if (bTime !== aTime) return bTime - aTime;
        return a.fileSizeBytes - b.fileSizeBytes;
      })
      .slice(0, MAX_READY_MODELS);
  }, [models]);

  const activeEngine = engines.find((e) => e.isActive) ?? engines[0] ?? null;
  const gpuBudgetBytes = lanes?.gpuBudgetBytes ?? 0;
  const ramTotalBytes = lanes?.ramTotalBytes ?? 0;
  const pcoreCount = lanes?.pcoreCount ?? 0;

  // Scenario C: Model running, blank conversation — calm compact single-row strip.
  if (status.state === "running") {
    const placementKey = lanes?.gpuPlacementMode
      ? (PLACEMENT_LABEL_KEY[lanes.gpuPlacementMode] ?? "lanes.placement.fullGpu")
      : status.plan
        ? status.plan.cpuMoeAll || status.plan.nCpuMoe !== null
          ? "lanes.placement.hybridMoe"
          : "lanes.placement.fullGpu"
        : null;
    const backendLabel = status.plan?.backend ?? lanes?.gpuBackend ?? null;
    const ctxLen = status.plan?.contextLength ?? null;

    return (
      <div
        data-testid="workbench-running-strip"
        className="mt-4 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs"
      >
        <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1">
          <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-500" />
          <span className="truncate font-semibold text-[var(--text-primary)]">
            {status.activeModelName ?? t("chat.emptyReadyTitle")}
          </span>
          {(placementKey || backendLabel) && (
            <span className="font-mono text-[11px] text-[var(--text-secondary)]">
              {[placementKey ? t(placementKey) : null, backendLabel].filter(Boolean).join(" · ")}
            </span>
          )}
          {ctxLen !== null && (
            <span className="rounded border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-[var(--text-secondary)]">
              CTX {ctxLen.toLocaleString()}
            </span>
          )}
          <button
            type="button"
            onClick={onOpenKnowledgeDrawer}
            className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-muted)]/70 px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] transition hover:border-[var(--text-muted)]/50 hover:text-[var(--text-primary)] cursor-pointer"
          >
            <BookOpen className="h-3 w-3" />
            <span className="font-mono tabular-nums">
              {ragReadyDocCount > 0
                ? t("workbench.ragAttached", { count: ragReadyDocCount })
                : t("workbench.ragMount")}
            </span>
          </button>
        </div>
        <button
          type="button"
          onClick={onOpenLauncher}
          className="shrink-0 rounded-md px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          {t("workbench.switchModel")}
        </button>
      </div>
    );
  }

  const hwLabelParts = [
    lanes?.gpuDeviceName ?? t("lanes.detecting"),
    ramTotalBytes > 0
      ? `${(ramTotalBytes / GIB).toFixed(1)} GiB ${
          lanes?.gpuUnifiedMemory ? t("lanes.umaLabel") : "RAM"
        }`
      : null,
    pcoreCount > 0 ? `${pcoreCount} P-Core` : null,
  ].filter(Boolean);

  return (
    <div
      data-testid={models.length > 0 ? "workbench-idle-sheet" : "workbench-empty-sheet"}
      className="mt-6 w-full max-w-[640px] overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
    >
      {/* Hardware Spec Strip */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 px-4 py-2.5 text-xs">
        <div className="flex min-w-0 items-center gap-2 text-[var(--text-secondary)]">
          <Cpu className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
          <span className="truncate font-mono text-[11px] tabular-nums text-[var(--text-primary)]">
            {hwLabelParts.join(" · ")}
          </span>
        </div>
        {lanes && (
          <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--text-secondary)]">
            {gpuBudgetBytes > 0
              ? t("workbench.directBudget", { size: formatGiB(gpuBudgetBytes) })
              : t("lanes.cpuFallback")}
          </span>
        )}
      </div>

      {models.length > 0 ? (
        <div>
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2 text-[11px]">
            <span className="font-semibold text-[var(--text-secondary)]">
              {t("workbench.readyModelsTitle")}
              <span className="ml-1.5 font-mono font-normal tabular-nums text-[var(--text-muted)]">
                ({models.length})
              </span>
            </span>
            {onNavigate && (
              <button
                type="button"
                onClick={() => onNavigate("models")}
                className="inline-flex items-center gap-1 font-medium text-[var(--text-secondary)] transition hover:text-[var(--text-primary)] cursor-pointer"
              >
                {t("workbench.openLibrary")}
                <ArrowRight className="h-3 w-3" />
              </button>
            )}
          </div>

          <div className="divide-y divide-[var(--border-subtle)]">
            {sortedModels.map((model) => {
              const isStartingThis = starting && selectedModelId === model.id;
              const placementKey = predictPlacementKey(model, gpuBudgetBytes, ramTotalBytes);
              const metaParts = [
                model.architecture || (model.isMoe ? "moe" : ""),
                model.quantLabel,
                formatGiB(model.fileSizeBytes),
                t(placementKey),
              ].filter(Boolean);

              return (
                <div
                  key={model.id}
                  className="flex items-center justify-between gap-3 px-4 py-2.5 transition hover:bg-[var(--bg-muted)]/35"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                        {model.displayName}
                      </span>
                      {model.isMoe && (
                        <span className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1 py-0.5 font-mono text-[9px] text-[var(--text-secondary)]">
                          MoE
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 truncate font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                      {metaParts.join(" · ")}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      disabled={starting}
                      onClick={() => void startModel(model.id)}
                      className="inline-flex items-center gap-1.5 rounded-md bg-[var(--cta)] px-2.5 py-1 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] cursor-pointer disabled:opacity-40"
                    >
                      {isStartingThis && <Loader2 className="h-3 w-3 animate-spin" />}
                      {isStartingThis
                        ? engineBootstrapPercent !== null
                          ? t("planner.autoInstallingEngine", { percent: engineBootstrapPercent })
                          : t("workbench.loadingBtn")
                        : t("workbench.loadBtn")}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setSelectedModelId(model.id);
                        onOpenLauncher();
                      }}
                      title={t("workbench.tuneTooltip")}
                      aria-label={t("workbench.tuneTooltip")}
                      className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <SlidersHorizontal className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>

          {runtimeError && (
            <div className="border-t border-red-500/25 bg-red-500/10 px-4 py-2 text-[11px] text-red-700 dark:text-red-300">
              {t(`errors.${runtimeError}`, { defaultValue: runtimeError })}
              {runtimeErrorDetail ? ` · ${runtimeErrorDetail}` : ""}
            </div>
          )}

          {/* Two compact hairline utility rows */}
          <div className="divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)] bg-[var(--bg-muted)]/30">
            <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 text-xs">
              <div className="min-w-0">
                <span className="font-medium text-[var(--text-primary)]">
                  {t("workbench.ragRowTitle")}
                </span>
                <span className="ml-2 font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                  {ragReadyDocCount > 0
                    ? t("workbench.ragRowDocs", { count: ragReadyDocCount })
                    : t("workbench.ragRowSpec", { count: pcoreCount || 6 })}
                </span>
              </div>
              <button
                type="button"
                onClick={onOpenKnowledgeDrawer}
                className="shrink-0 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                {t("workbench.openRagBtn")}
              </button>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 text-xs">
              <div className="min-w-0">
                <span className="font-medium text-[var(--text-primary)]">
                  {t("workbench.reuseRowTitle")}
                </span>
                <span className="ml-2 font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                  {lastScanSummary
                    ? t("workbench.scanDone", { count: lastScanSummary.models.length })
                    : t("workbench.reuseRowHint")}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  disabled={scanning}
                  onClick={() => void scanExternal()}
                  className="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer disabled:opacity-40"
                >
                  {scanning ? (
                    <Loader2 className="h-3 w-3 animate-spin" />
                  ) : (
                    <FolderSearch className="h-3 w-3" />
                  )}
                  {t("workbench.scanExternalBtn")}
                </button>
                {onNavigate && (
                  <button
                    type="button"
                    onClick={() => onNavigate("models")}
                    className="rounded-md px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    {t("workbench.exploreBtn")}
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      ) : (
        <ChatWorkbenchChecklist
          activeEngine={activeEngine}
          gpuBudgetBytes={gpuBudgetBytes}
          ramTotalBytes={ramTotalBytes}
          scanning={scanning}
          lastScanSummary={lastScanSummary}
          onScanExternal={() => void scanExternal()}
          onNavigate={onNavigate}
        />
      )}
    </div>
  );
}
