import { useTranslation } from "react-i18next";
import { Cpu, Download, Loader2, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { formatBytes } from "@/core/components/format";
import { ProgressBar } from "@/core/components/ProgressBar";
import type {
  NpuAcceleratorStatus,
  RagEngineProgressEvent,
  RagEngineStatus,
} from "@/core/types/ipc";
import type { NpuInstallProgressEvent } from "./useProjectRagStore";

interface RagEngineStatusCardProps {
  engineStatus: RagEngineStatus | null;
  engineProgress: RagEngineProgressEvent | null;
  installingEngine: boolean;
  npuStatus: NpuAcceleratorStatus | null;
  npuProgress: NpuInstallProgressEvent | null;
  installingNpu: boolean;
  allowRemoteDownloads: boolean;
  onInstallEngine: () => void;
  onInstallNpu: () => void;
  onToggleNpu: (enabled: boolean) => void;
}

export function RagEngineStatusCard({
  engineStatus,
  engineProgress,
  installingEngine,
  npuStatus,
  npuProgress,
  installingNpu,
  allowRemoteDownloads,
  onInstallEngine,
  onInstallNpu,
  onToggleNpu,
}: RagEngineStatusCardProps) {
  const { t } = useTranslation();
  const npuInstalled = Boolean(
    npuStatus?.runtimeInstalled && npuStatus?.fp16ModelsInstalled,
  );
  const npuActive = npuStatus?.activeLane === "intel_npu_openvino";

  return (
    <div className="space-y-2.5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/45 p-3.5">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
            <Cpu className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>{t("chat.rag.engineTitle")}</span>
          </div>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            {t("chat.rag.engineSpec", {
              embed: engineStatus?.embeddingModelName ?? "IBM Granite-97M-R2 (INT8)",
              rerank: engineStatus?.rerankerModelName ?? "mMARCO-mMiniLMv2-L12 (INT8)",
              license: engineStatus?.license ?? "Apache-2.0",
            })}
          </p>
        </div>
        {engineStatus?.installed ? (
          <Badge className="border-emerald-500/35 bg-emerald-500/12 text-emerald-700 dark:text-emerald-300">
            {t("chat.rag.engineReady")}
          </Badge>
        ) : (
          <Badge className="border-amber-500/35 bg-amber-500/12 text-amber-700 dark:text-amber-300">
            {t("chat.rag.engineNotInstalled", {
              size: formatBytes(engineStatus?.totalSizeBytes ?? 258_862_446),
            })}
          </Badge>
        )}
      </div>

      {!engineStatus?.installed && (
        <div className="space-y-2 pt-0.5">
          {installingEngine ? (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-[11px] text-[var(--text-secondary)]">
                <span className="flex items-center gap-1.5">
                  <Loader2 className="h-3 w-3 animate-spin text-[var(--accent)]" />
                  {t("chat.rag.installingEngine", {
                    percent: Math.round(engineProgress?.percent ?? 0),
                  })}
                </span>
                {engineProgress?.speedBps ? (
                  <span className="font-mono text-[10.5px] text-[var(--text-muted)]">
                    {formatBytes(engineProgress.speedBps)}/s
                  </span>
                ) : null}
              </div>
              <ProgressBar value={engineProgress?.percent ?? 5} max={100} />
            </div>
          ) : allowRemoteDownloads ? (
            <Button size="sm" variant="primary" onClick={onInstallEngine}>
              <Download className="h-3.5 w-3.5" />
              {t("chat.rag.installEngineBtn")}
            </Button>
          ) : (
            <div className="text-[11px] text-[var(--text-secondary)]">
              {t("governance.offlineEngineNotice")}
            </div>
          )}
        </div>
      )}

      {npuStatus?.hardwareDetected && (
        <div
          data-testid="rag-npu-strip"
          className="mt-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2"
        >
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
              <Zap className="h-3.5 w-3.5 text-sky-500" />
              <span>{npuStatus.deviceName ?? "Intel AI Boost NPU"}</span>
              <Badge
                className={
                  npuActive
                    ? "border-sky-500/35 bg-sky-500/12 text-sky-700 dark:text-sky-300"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)]"
                }
              >
                {npuActive
                  ? t("chat.rag.npuActiveBadge")
                  : t("chat.rag.npuFallbackBadge")}
              </Badge>
            </div>
            <p className="mt-0.5 text-[10.5px] text-[var(--text-muted)]">
              {t("chat.rag.npuLowPowerDesc")}
            </p>
            {installingNpu && (
              <div className="mt-1.5 space-y-1">
                <div className="text-[10.5px] text-[var(--text-secondary)]">
                  {t("chat.rag.npuInstalling", {
                    percent: Math.round(npuProgress?.percent ?? 10),
                  })}
                </div>
                <ProgressBar value={npuProgress?.percent ?? 10} max={100} />
              </div>
            )}
          </div>

          {npuInstalled ? (
            <button
              type="button"
              role="switch"
              aria-checked={npuStatus.enabled}
              aria-label={t("chat.rag.npuSwitchLabel")}
              onClick={() => onToggleNpu(!npuStatus.enabled)}
              className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition cursor-pointer ${
                npuStatus.enabled ? "bg-sky-500" : "bg-[var(--bg-well)]"
              }`}
            >
              <span
                className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-xs transition ${
                  npuStatus.enabled ? "translate-x-4.5" : "translate-x-1"
                }`}
              />
            </button>
          ) : allowRemoteDownloads ? (
            <Button
              size="sm"
              disabled={installingNpu}
              onClick={onInstallNpu}
            >
              <Download className="h-3 w-3" />
              {t("chat.rag.npuInstallBtn", {
                size: formatBytes(npuStatus.bundleSizeBytes || 282_796_359),
              })}
            </Button>
          ) : null}
        </div>
      )}
    </div>
  );
}
