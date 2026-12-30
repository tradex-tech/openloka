import { useTranslation } from "react-i18next";
import { Gauge, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { formatDurationMs } from "@/core/components/format";
import { MetricRangeBar } from "@/core/components/TelemetryWidgets";
import type { BenchmarkResult, HardwareCalibrationProfile } from "@/core/types/ipc";

interface HardwareBenchmarksSectionProps {
  hasInstalledEngine: boolean;
  isTauri: boolean;
  modelRunning: boolean;
  calibration: HardwareCalibrationProfile | null;
  calibrating: boolean;
  calError: string | null;
  onRunCalibration: () => void;
  benchResult: BenchmarkResult | null;
  benchRunning: boolean;
  benchError: string | null;
  onRunBenchmark: () => void;
}

export function HardwareBenchmarksSection({
  hasInstalledEngine,
  isTauri,
  modelRunning,
  calibration,
  calibrating,
  calError,
  onRunCalibration,
  benchResult,
  benchRunning,
  benchError,
  onRunBenchmark,
}: HardwareBenchmarksSectionProps) {
  const { t } = useTranslation();

  return (
    <>
      <Card className="space-y-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <RefreshCw
                className={`h-4 w-4 shrink-0 text-[var(--accent)] ${calibrating ? "animate-spin" : ""}`}
              />
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("hardware.calibrationTitle")}
              </h2>
              {calibration && (
                <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                  {calibration.preferF16KvWhenGenerous
                    ? calibration.preferFaOffForF16
                      ? "F16 KV · FA Off"
                      : "F16 KV · FA On"
                    : "Q8_0 KV · FA On"}
                </Badge>
              )}
            </div>
            <p className="mt-1 text-xs text-[var(--text-muted)]">{t("hardware.calibrationDesc")}</p>
          </div>
          <Button
            variant="primary"
            size="sm"
            disabled={calibrating || !hasInstalledEngine || !isTauri}
            onClick={onRunCalibration}
          >
            <Gauge className="h-3.5 w-3.5" />
            {calibrating ? t("hardware.calibrationRunning") : t("hardware.calibrationRun")}
          </Button>
        </div>

        {calError && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {calError}
          </div>
        )}

        {calibration && (
          <div className="grid gap-3 border-t border-[var(--border-subtle)] pt-4 sm:grid-cols-3">
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
              <div className="text-[11px] text-[var(--text-muted)]">FA Off · F16 KV</div>
              <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                {calibration.fa0F16Tps.toFixed(1)} tok/s
              </div>
            </div>
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
              <div className="text-[11px] text-[var(--text-muted)]">FA On · F16 KV</div>
              <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                {calibration.fa1F16Tps.toFixed(1)} tok/s
              </div>
            </div>
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
              <div className="text-[11px] text-[var(--text-muted)]">FA On · Q8_0 KV</div>
              <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                {calibration.fa1Q8Tps.toFixed(1)} tok/s
              </div>
            </div>
          </div>
        )}
      </Card>

      <Card className="space-y-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Gauge className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("hardware.benchmarkTitle")}
              </h2>
              {!modelRunning && (
                <span className="text-xs text-[var(--text-muted)]">
                  · {t("hardware.benchmarkNeedModel")}
                </span>
              )}
            </div>
            <p className="mt-1 text-xs text-[var(--text-muted)]">{t("hardware.benchmarkDesc")}</p>
          </div>
          <Button
            variant="primary"
            size="sm"
            disabled={benchRunning || !modelRunning}
            onClick={onRunBenchmark}
          >
            <Gauge className={`h-3.5 w-3.5 ${benchRunning ? "animate-pulse" : ""}`} />
            {benchRunning ? t("hardware.benchmarkRunning") : t("hardware.benchmarkRun")}
          </Button>
        </div>

        {benchError && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {benchError}
          </div>
        )}

        {benchResult && (
          <div className="grid items-center gap-5 border-t border-[var(--border-subtle)] pt-4 md:grid-cols-5">
            <div className="space-y-3 md:col-span-3">
              <MetricRangeBar
                label={t("hardware.benchmarkPrefill")}
                valueLabel={`${benchResult.promptTokensPerSec.toFixed(1)} tok/s`}
                value={benchResult.promptTokensPerSec}
                max={Math.max(benchResult.promptTokensPerSec, 800)}
                color="var(--accent-sky)"
              />
              <MetricRangeBar
                label={t("hardware.benchmarkDecode")}
                valueLabel={`${benchResult.decodeTokensPerSec.toFixed(1)} tok/s`}
                value={benchResult.decodeTokensPerSec}
                max={Math.max(benchResult.decodeTokensPerSec, 120)}
                color="var(--accent-emerald)"
              />
            </div>
            <div className="grid grid-cols-3 gap-2.5 text-center md:col-span-2">
              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
                <div className="text-[11px] text-[var(--text-muted)]">
                  {t("hardware.benchmarkTtft")}
                </div>
                <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                  {formatDurationMs(benchResult.ttftMs)}
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
                <div className="text-[11px] text-[var(--text-muted)]">
                  {t("hardware.benchmarkVram")}
                </div>
                <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                  {benchResult.peakVramMb !== null
                    ? `${(benchResult.peakVramMb / 1024).toFixed(1)} GiB`
                    : "—"}
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
                <div className="text-[11px] text-[var(--text-muted)]">
                  {t("hardware.benchmarkRam")}
                </div>
                <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                  {benchResult.peakRamMb !== null
                    ? `${(benchResult.peakRamMb / 1024).toFixed(1)} GiB`
                    : "—"}
                </div>
              </div>
            </div>
          </div>
        )}
      </Card>
    </>
  );
}
