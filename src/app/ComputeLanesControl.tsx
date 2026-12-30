import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ChevronDown,
  Cpu,
  HardDrive,
  RefreshCw,
  SlidersHorizontal,
  X,
  Zap,
} from "lucide-react";
import { formatBytes, formatGiB } from "@/core/components/format";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";

interface ComputeLanesControlProps {
  onOpenLauncher: () => void;
  onOpenHardware: () => void;
}

const PLACEMENT_LABEL_KEY: Record<string, string> = {
  uma_direct: "lanes.placement.umaDirect",
  full_gpu: "lanes.placement.fullGpu",
  hybrid_moe: "lanes.placement.hybridMoe",
  nvme_stretch: "lanes.placement.nvmeStretch",
  cpu_only: "lanes.placement.cpuOnly",
};

const AUX_TASK_LABEL_KEY: Record<string, string> = {
  rag_query: "lanes.auxTask.ragQuery",
  rag_ingest: "lanes.auxTask.ragIngest",
  rag_watch_sync: "lanes.auxTask.ragWatchSync",
  ocr: "lanes.auxTask.ocr",
};

export function ComputeLanesControl({
  onOpenLauncher,
  onOpenHardware,
}: ComputeLanesControlProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  const status = useRuntimeStore((s) => s.status);
  const studioStatus = useRuntimeStore((s) => s.studioStatus);
  const lanes = useRuntimeStore((s) => s.lanes);
  const refreshLanes = useRuntimeStore((s) => s.refreshLanes);
  const stopModel = useRuntimeStore((s) => s.stopModel);
  const unloadStudioRuntime = useRuntimeStore((s) => s.unloadStudioRuntime);

  useEffect(() => {
    if (!open) return undefined;
    const onPointerDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const isLlmRunning = status.state === "running";
  const isLlmBusy = status.state === "starting" || status.state === "falling_back";
  const isStudioResident = !isLlmRunning && !isLlmBusy && studioStatus.active;
  const isError = status.state === "error";

  const gpuHolder =
    lanes?.gpuHolder ?? (isLlmRunning || isLlmBusy ? "llm" : isStudioResident ? "studio" : null);
  const gpuActive = gpuHolder !== null;
  const auxActive = Boolean(lanes?.auxActive);
  const isNpuAux = lanes?.auxAcceleratorKind === "intel_npu_openvino";
  const nvmeActive = Boolean(lanes?.nvmeStreamActive);
  const ioringActive = Boolean(lanes?.ioringMoeActive);

  const primaryDotClass = isLlmRunning
    ? "bg-emerald-500"
    : isLlmBusy || studioStatus.busy
      ? "bg-amber-500 animate-pulse"
      : isStudioResident
        ? "bg-sky-500"
        : isError
          ? "bg-red-500"
          : "bg-[var(--text-muted)]/55";

  const gpuLaneDotClass =
    gpuHolder === "llm"
      ? isLlmBusy
        ? "bg-amber-500 animate-pulse"
        : "bg-emerald-500"
      : gpuHolder === "studio" || gpuHolder === "onnx_gpu"
        ? "bg-sky-500"
        : "bg-[var(--text-muted)]/40";

  const auxLaneDotClass = auxActive
    ? "bg-sky-500 animate-pulse"
    : isNpuAux
      ? "bg-sky-500"
      : "bg-[var(--text-muted)]/40";

  const nvmeLaneDotClass = nvmeActive
    ? "bg-amber-500 animate-pulse"
    : "bg-[var(--text-muted)]/40";

  const compactLabel =
    isLlmRunning || isLlmBusy
      ? (status.activeModelName ?? t(`planner.state.${status.state}`))
      : isStudioResident
        ? `Studio · ${studioStatus.modelName ?? "sd-server"}`
        : `${t("lanes.idle")} · ${lanes?.gpuShortName ?? "CPU"}`;

  const ramTotal = lanes?.ramTotalBytes ?? 0;
  const ramAvailable = lanes?.ramAvailableBytes ?? 0;
  const ramUsed = Math.max(0, ramTotal - ramAvailable);
  const ramPct = ramTotal > 0 ? Math.min(100, Math.round((ramUsed / ramTotal) * 100)) : 0;

  const placementKey = lanes?.gpuPlacementMode
    ? (PLACEMENT_LABEL_KEY[lanes.gpuPlacementMode] ?? "lanes.placement.fullGpu")
    : null;
  const auxTaskLabel = (task: string | null | undefined) => {
    if (!task) return null;
    const key = AUX_TASK_LABEL_KEY[task];
    return key ? t(key) : task;
  };

  const handleToggle = () => {
    const next = !open;
    setOpen(next);
    if (next) {
      void refreshLanes();
    }
  };

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      await refreshLanes(true);
    } finally {
      setRefreshing(false);
    }
  };

  const studioIdleHint =
    isStudioResident && studioStatus.idleSecondsRemaining !== null
      ? t("shell.studioIdleTooltip", {
          mins: Math.floor(Number(studioStatus.idleSecondsRemaining) / 60),
          secs: String(Number(studioStatus.idleSecondsRemaining) % 60).padStart(2, "0"),
        })
      : t("lanes.triggerTitle");

  return (
    <div ref={containerRef} className="relative flex items-center">
      <button
        type="button"
        data-testid="compute-lanes-trigger"
        onClick={handleToggle}
        title={studioIdleHint}
        aria-expanded={open}
        aria-haspopup="dialog"
        className="inline-flex h-7 max-w-[272px] items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2 text-xs transition hover:border-[var(--text-muted)]/45 hover:bg-[var(--bg-well)] cursor-pointer"
      >
        <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${primaryDotClass}`} />
        <span className="truncate font-medium text-[var(--text-primary)]">{compactLabel}</span>
        <span aria-hidden="true" className="h-3.5 w-px shrink-0 bg-[var(--border-subtle)]" />
        <span className="inline-flex shrink-0 items-center gap-1.5 font-mono text-[10px] tracking-tight tabular-nums">
          <span
            className={`inline-flex items-center gap-1 ${
              gpuActive ? "text-[var(--text-primary)]" : "text-[var(--text-muted)]"
            }`}
          >
            <span className={`h-1.5 w-1.5 rounded-full ${gpuLaneDotClass}`} />
            GPU
          </span>
          <span
            className={`inline-flex items-center gap-1 ${
              auxActive || isNpuAux ? "text-[var(--text-primary)]" : "text-[var(--text-muted)]"
            }`}
          >
            <span className={`h-1.5 w-1.5 rounded-full ${auxLaneDotClass}`} />
            {isNpuAux ? "NPU" : "P"}
          </span>
          <span
            className={`inline-flex items-center gap-1 ${
              nvmeActive ? "text-[var(--accent-amber)]" : "text-[var(--text-muted)]"
            }`}
          >
            <span className={`h-1.5 w-1.5 rounded-full ${nvmeLaneDotClass}`} />
            NVMe
          </span>
        </span>
        <ChevronDown
          className={`h-3 w-3 shrink-0 text-[var(--text-muted)] transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open && (
        <div
          role="dialog"
          data-testid="compute-lanes-popover"
          aria-label={t("lanes.popoverTitle")}
          className="absolute top-full right-0 z-50 mt-2 w-[360px] overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl ring-1 ring-black/5 dark:ring-white/5"
        >
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 px-3.5 py-2.5">
            <span className="text-xs font-semibold tracking-tight text-[var(--text-primary)]">
              {t("lanes.popoverTitle")}
            </span>
            <button
              type="button"
              onClick={() => void handleRefresh()}
              disabled={refreshing}
              title={t("common.refresh")}
              aria-label={t("common.refresh")}
              className="rounded-md p-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer disabled:opacity-40"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? "animate-spin" : ""}`} />
            </button>
          </div>

          <div className="divide-y divide-[var(--border-subtle)]">
            <div className="px-3.5 py-3">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--text-secondary)]">
                    <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${gpuLaneDotClass}`} />
                    <span>{t("lanes.gpuLaneTitle")}</span>
                    {placementKey && gpuActive && (
                      <span className="rounded border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1.5 py-0.5 font-mono text-[10px] font-normal text-[var(--text-primary)]">
                        {t(placementKey)}
                      </span>
                    )}
                  </div>
                  <div className="mt-1 truncate text-xs font-medium text-[var(--text-primary)]">
                    {lanes?.gpuDeviceName ?? t("lanes.detecting")}
                  </div>
                </div>
                {(isLlmRunning || (isStudioResident && !studioStatus.busy)) && (
                  <button
                    type="button"
                    onClick={() =>
                      void (isLlmRunning ? stopModel() : unloadStudioRuntime())
                    }
                    className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:border-red-500/40 hover:bg-red-500/10 hover:text-red-600 dark:hover:text-red-400 cursor-pointer"
                  >
                    <X className="h-3 w-3" />
                    {t("lanes.release")}
                  </button>
                )}
              </div>
              <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-[11px]">
                <span className="truncate text-[var(--text-secondary)]">
                  {gpuActive
                    ? `${lanes?.gpuActiveLabel ?? compactLabel}${lanes?.gpuBackend ? ` · ${lanes.gpuBackend}` : ""}`
                    : t("lanes.standby")}
                </span>
                {lanes && (
                  <span className="shrink-0 font-mono tabular-nums text-[var(--text-muted)]">
                    {lanes.gpuBudgetBytes > 0
                      ? `${lanes.gpuUnifiedMemory ? t("lanes.umaLabel") : t("lanes.vramLabel")} · ${formatGiB(lanes.gpuBudgetBytes)}`
                      : t("lanes.cpuFallback")}
                  </span>
                )}
              </div>
            </div>

            <div className="px-3.5 py-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--text-secondary)]">
                  <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${auxLaneDotClass}`} />
                  <span>
                    {isNpuAux ? t("lanes.auxLaneTitleNpu") : t("lanes.auxLaneTitle")}
                  </span>
                </div>
                <span className="font-mono text-[10px] tabular-nums text-[var(--text-muted)]">
                  {lanes
                    ? isNpuAux
                      ? t("lanes.auxSpecNpu", {
                          device: lanes.npuDeviceName ?? "AI Boost",
                        })
                      : t("lanes.auxSpec", { count: lanes.pcoreCount })
                    : t("lanes.detecting")}
                </span>
              </div>
              <div className="mt-1.5 flex items-center justify-between gap-2 text-[11px]">
                <span className="inline-flex items-center gap-1.5 text-[var(--text-primary)]">
                  {isNpuAux ? (
                    <Zap className="h-3.5 w-3.5 text-sky-500" />
                  ) : (
                    <Cpu className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                  )}
                  {auxActive
                    ? t("lanes.auxRunning", {
                        task: auxTaskLabel(lanes?.auxActiveTask) ?? t("lanes.auxTask.default"),
                      })
                    : t("lanes.standby")}
                </span>
                {lanes?.auxLastElapsedMs !== null && lanes?.auxLastElapsedMs !== undefined ? (
                  <span className="shrink-0 font-mono tabular-nums text-[var(--text-secondary)]">
                    {t("lanes.auxLast", {
                      task: auxTaskLabel(lanes.auxLastTask) ?? t("lanes.auxTask.default"),
                      ms: lanes.auxLastElapsedMs,
                    })}
                  </span>
                ) : (
                  <span className="font-mono text-[10px] tabular-nums text-[var(--text-muted)]">
                    {t("lanes.auxNoRuns")}
                  </span>
                )}
              </div>
            </div>

            <div className="px-3.5 py-3">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="flex items-center gap-1.5 font-medium text-[var(--text-secondary)]">
                  <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${nvmeLaneDotClass}`} />
                  {t("lanes.memLaneTitle")}
                </span>
                <span className="font-mono tabular-nums text-[var(--text-primary)]">
                  {ramTotal > 0
                    ? `${formatGiB(ramUsed)} / ${formatGiB(ramTotal)}`
                    : "--"}
                </span>
              </div>
              <div className="mt-2 h-[3px] w-full overflow-hidden rounded-full bg-[var(--bg-well)]">
                <div
                  className={`h-full transition-all ${
                    ramPct >= 88 ? "bg-amber-500" : "bg-[var(--text-primary)]/70"
                  }`}
                  style={{ width: `${ramPct}%` }}
                />
              </div>
              <div className="mt-2 flex items-center justify-between gap-2 text-[11px] text-[var(--text-secondary)]">
                <span className="inline-flex items-center gap-1.5">
                  <HardDrive className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                  <span className="font-mono tabular-nums">
                    {t("lanes.kvCacheStat", {
                      count: lanes?.kvCachedCount ?? 0,
                      size: formatBytes(lanes?.kvCachedBytes ?? 0),
                    })}
                  </span>
                </span>
                {ioringActive ? (
                  <span className="rounded border border-amber-500/30 bg-amber-500/10 px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent-amber)]">
                    {t("lanes.ioringStreaming")}
                  </span>
                ) : nvmeActive ? (
                  <span className="rounded border border-amber-500/30 bg-amber-500/10 px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent-amber)]">
                    {t("lanes.nvmeStreaming")}
                  </span>
                ) : null}
              </div>
            </div>
          </div>

          <div className="flex items-center justify-between border-t border-[var(--border-subtle)] bg-[var(--bg-muted)]/45 px-3 py-2 text-xs">
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onOpenLauncher();
              }}
              className="inline-flex items-center gap-1.5 rounded-md px-2 py-1 font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-well)] cursor-pointer"
            >
              <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
              {t("lanes.openLauncher")}
            </button>
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                onOpenHardware();
              }}
              className="rounded-md px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {t("lanes.openHardware")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
