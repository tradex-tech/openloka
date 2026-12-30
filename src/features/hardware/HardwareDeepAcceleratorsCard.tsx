import { useTranslation } from "react-i18next";
import { Cpu, Download, Gauge, HardDrive, ShieldCheck, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { formatBytes } from "@/core/components/format";
import { ProgressBar } from "@/core/components/ProgressBar";
import type { IoRingMoeStatus, NpuAcceleratorStatus } from "@/core/types/ipc";

interface HardwareDeepAcceleratorsCardProps {
  npuStatus: NpuAcceleratorStatus | null;
  npuInstalling: boolean;
  npuProgressPct: number | null;
  ioringStatus: IoRingMoeStatus | null;
  ioringBenchmarking: boolean;
  allowRemoteDownloads: boolean;
  onInstallNpu: () => void;
  onToggleNpu: (enabled: boolean) => void;
  onToggleIoRing: (enabled: boolean) => void;
  onBenchmarkIoRing: () => void;
}

export function HardwareDeepAcceleratorsCard({
  npuStatus,
  npuInstalling,
  npuProgressPct,
  ioringStatus,
  ioringBenchmarking,
  allowRemoteDownloads,
  onInstallNpu,
  onToggleNpu,
  onToggleIoRing,
  onBenchmarkIoRing,
}: HardwareDeepAcceleratorsCardProps) {
  const { t } = useTranslation();

  const npuReady = Boolean(
    npuStatus?.hardwareDetected &&
      npuStatus?.runtimeInstalled &&
      npuStatus?.fp16ModelsInstalled,
  );
  const npuActive = npuStatus?.activeLane === "intel_npu_openvino";

  return (
    <Card data-testid="hardware-deep-accelerators" className="space-y-4 p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <Cpu className="h-4 w-4 shrink-0 text-[var(--accent)]" />
            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
              {t("hardware.deepAccelTitle")}
            </h2>
            <Badge className="border-[var(--border-subtle)] bg-[var(--bg-muted)] font-mono text-[10.5px] text-[var(--text-secondary)]">
              {t("hardware.deepAccelSentinelBadge")}
            </Badge>
          </div>
          <p className="mt-1 text-xs text-[var(--text-muted)]">
            {t("hardware.deepAccelSubtitle")}
          </p>
        </div>
      </div>

      <div className="grid gap-4 md:grid-cols-2">
        {/* Card A: Intel AI Boost NPU OpenVINO FP16 Static-Bucket Low-Power Accelerator */}
        <div
          data-testid="npu-accelerator-panel"
          className="flex flex-col justify-between space-y-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/35 p-4"
        >
          <div className="space-y-2">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                  <Zap className="h-3.5 w-3.5 shrink-0 text-sky-500" />
                  <span>{t("hardware.npuCardTitle")}</span>
                </div>
                <div className="mt-1 font-mono text-[11px] text-[var(--text-secondary)]">
                  {npuStatus?.hardwareDetected
                    ? `${npuStatus.deviceName ?? "Intel(R) AI Boost"} · +0 MB GPU`
                    : t("hardware.npuNotDetected")}
                </div>
              </div>

              {npuReady ? (
                <button
                  type="button"
                  role="switch"
                  aria-checked={npuStatus?.enabled ?? false}
                  aria-label={t("hardware.npuCardTitle")}
                  onClick={() => onToggleNpu(!npuStatus?.enabled)}
                  className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition cursor-pointer ${
                    npuStatus?.enabled ? "bg-sky-500" : "bg-[var(--bg-well)]"
                  }`}
                >
                  <span
                    className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition ${
                      npuStatus?.enabled ? "translate-x-4.5" : "translate-x-1"
                    }`}
                  />
                </button>
              ) : (
                <Badge className="border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)]">
                  {npuStatus?.hardwareDetected
                    ? t("hardware.npuPluginOptional")
                    : t("hardware.npuCpuPcoreActive")}
                </Badge>
              )}
            </div>

            <p className="text-[11px] leading-relaxed text-[var(--text-muted)]">
              {t("hardware.npuCardDesc")}
            </p>
          </div>

          <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
            {npuInstalling ? (
              <div className="space-y-1.5">
                <div className="flex items-center justify-between text-[11px] text-[var(--text-secondary)]">
                  <span>
                    {t("chat.rag.npuInstalling", {
                      percent: Math.round(npuProgressPct ?? 10),
                    })}
                  </span>
                </div>
                <ProgressBar value={npuProgressPct ?? 10} max={100} />
              </div>
            ) : (
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
                <Badge
                  className={
                    npuActive
                      ? "border-sky-500/35 bg-sky-500/12 text-sky-700 dark:text-sky-300"
                      : "border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]"
                  }
                >
                  {npuActive
                    ? t("hardware.npuLaneActive")
                    : t("hardware.npuCpuPcoreActive")}
                </Badge>

                {npuStatus?.hardwareDetected && !npuReady && allowRemoteDownloads && (
                  <Button size="sm" variant="primary" onClick={onInstallNpu}>
                    <Download className="h-3.5 w-3.5" />
                    {t("chat.rag.npuInstallBtn", {
                      size: formatBytes(npuStatus.bundleSizeBytes || 282_796_359),
                    })}
                  </Button>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Card B: Windows 11 IoRing (QD=24) Direct-I/O Oversized Sparse-MoE Engine */}
        <div
          data-testid="ioring-moe-panel"
          className="flex flex-col justify-between space-y-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/35 p-4"
        >
          <div className="space-y-2">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                  <HardDrive className="h-3.5 w-3.5 shrink-0 text-amber-500" />
                  <span>{t("hardware.ioringCardTitle")}</span>
                </div>
                <div className="mt-1 font-mono text-[11px] text-[var(--text-secondary)]">
                  {ioringStatus?.osIoringSupported
                    ? `Win11 IoRing v${ioringStatus.negotiatedIoringVersion ?? 300} · QD=${ioringStatus.queueDepth} · LFU ${ioringStatus.hotCacheBudgetMib} MiB`
                    : t("hardware.ioringWin10Fallback")}
                </div>
              </div>

              <button
                type="button"
                role="switch"
                aria-checked={ioringStatus?.enabled ?? false}
                aria-label={t("hardware.ioringCardTitle")}
                disabled={!ioringStatus?.osIoringSupported}
                onClick={() => onToggleIoRing(!(ioringStatus?.enabled ?? true))}
                className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition cursor-pointer disabled:opacity-50 ${
                  ioringStatus?.enabled && ioringStatus?.osIoringSupported
                    ? "bg-emerald-500"
                    : "bg-[var(--bg-well)]"
                }`}
              >
                <span
                  className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition ${
                    ioringStatus?.enabled && ioringStatus?.osIoringSupported
                      ? "translate-x-4.5"
                      : "translate-x-1"
                  }`}
                />
              </button>
            </div>

            <p className="text-[11px] leading-relaxed text-[var(--text-muted)]">
              {t("hardware.ioringCardDesc")}
            </p>
          </div>

          <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
            {ioringStatus?.measuredIoringGbps != null &&
              ioringStatus?.measuredMmapGbps != null && (
                <div className="grid grid-cols-3 gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2 text-center font-mono text-[11px] tabular-nums">
                  <div>
                    <div className="text-[10px] text-[var(--text-muted)]">mmap</div>
                    <div className="font-semibold text-[var(--text-secondary)]">
                      {ioringStatus.measuredMmapGbps.toFixed(2)} GB/s
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] text-[var(--text-muted)]">IoRing QD=24</div>
                    <div className="font-semibold text-[var(--text-primary)]">
                      {ioringStatus.measuredIoringGbps.toFixed(2)} GB/s
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] text-[var(--text-muted)]">
                      {t("hardware.ioringSpeedupLabel")}
                    </div>
                    <div className="font-semibold text-emerald-600 dark:text-emerald-400">
                      {(ioringStatus.speedupRatio ?? 1).toFixed(2)}x
                    </div>
                  </div>
                </div>
              )}

            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
              <span className="inline-flex items-center gap-1 text-[var(--text-secondary)]">
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-500" />
                {ioringStatus?.sentinelVerified
                  ? t("hardware.ioringSentinelVerified")
                  : t("hardware.ioringSentinelStandby")}
              </span>
              <Button
                size="sm"
                disabled={ioringBenchmarking || !ioringStatus?.osIoringSupported}
                onClick={onBenchmarkIoRing}
              >
                <Gauge className={`h-3.5 w-3.5 ${ioringBenchmarking ? "animate-pulse" : ""}`} />
                {ioringBenchmarking
                  ? t("hardware.ioringBenchRunning")
                  : t("hardware.ioringBenchBtn")}
              </Button>
            </div>
          </div>
        </div>
      </div>
    </Card>
  );
}
