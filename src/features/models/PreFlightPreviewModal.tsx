import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, CheckCircle2, Download, Info, Loader2, ShieldAlert, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { MemoryTierBar } from "@/core/components/MemoryTierBar";
import { Modal } from "@/core/components/Modal";
import {
  LatestBuildBadge,
  VariantUpdateCaption,
} from "@/core/components/FreshnessBadge";
import { ModelTraitBadges } from "@/core/components/ModelTraitBadges";
import { TrustBadge } from "@/core/components/TrustBadge";
import { formatBytes, ratingBadgeClass } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type {
  AuditFinding,
  DownloadTask,
  LlmAcceleratorPack,
  PreFlightResult,
  RemoteModelResult,
  SecurityAuditReport,
  TrustTier,
} from "@/core/types/ipc";

const TRUST_RANK: Record<TrustTier, number> = {
  verified: 0,
  community: 1,
  high_risk: 2,
};

function mergeSecurityReports(
  searchSec: SecurityAuditReport | null | undefined,
  probedSec: SecurityAuditReport | null | undefined,
): SecurityAuditReport | null {
  if (!searchSec && !probedSec) return null;
  if (!searchSec) return probedSec ?? null;
  if (!probedSec) return searchSec;
  const stricter =
    TRUST_RANK[searchSec.trustTier] >= TRUST_RANK[probedSec.trustTier]
      ? searchSec.trustTier
      : probedSec.trustTier;
  const seen = new Set<string>();
  const findings: AuditFinding[] = [];
  for (const f of [...searchSec.findings, ...probedSec.findings]) {
    const key = `${f.code}:${f.detail}`;
    if (!seen.has(key)) {
      seen.add(key);
      findings.push(f);
    }
  }
  return {
    trustTier: stricter,
    publisher: probedSec.publisher || searchSec.publisher,
    isVerifiedPublisher: searchSec.isVerifiedPublisher || probedSec.isVerifiedPublisher,
    sha256Expected: searchSec.sha256Expected ?? probedSec.sha256Expected,
    sha256Verified: searchSec.sha256Verified || probedSec.sha256Verified,
    templateAuditStatus: probedSec.templateAuditStatus || searchSec.templateAuditStatus,
    findings,
    blockedByDefault: Boolean(searchSec.blockedByDefault || probedSec.blockedByDefault),
    suggestedSafeTemplate:
      probedSec.suggestedSafeTemplate ?? searchSec.suggestedSafeTemplate,
  };
}
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { ActiveDownloadButton } from "./downloadMatch";
import { basenameOf } from "./groupResults";

const MIN_DENSE_TARGET_BYTES = 7 * 1024 * 1024 * 1024;

function findMatchingPackForMeta(
  packs: ReadonlyArray<LlmAcceleratorPack>,
  meta: NonNullable<PreFlightResult["metadata"]>,
): LlmAcceleratorPack | undefined {
  if (meta.isMoe || meta.totalFileBytes < MIN_DENSE_TARGET_BYTES) return undefined;
  if ((meta.nextnPredictLayers ?? 0) > 0) return undefined;
  const arch = meta.architecture.trim().toLowerCase();
  return packs.find(
    (p) =>
      p.sizeBytes * 4 <= meta.totalFileBytes &&
      p.targetArch.trim().toLowerCase() === arch,
  );
}

interface PreFlightPreviewModalProps {
  item: RemoteModelResult | null;
  activeDownload?: DownloadTask;
  onGoToDownloads?: () => void;
  onClose: () => void;
  onConfirmDownload: (item: RemoteModelResult, includeAccelerator?: boolean) => void;
}

export function PreFlightPreviewModal({
  item,
  activeDownload,
  onGoToDownloads,
  onClose,
  onConfirmDownload,
}: PreFlightPreviewModalProps) {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<PreFlightResult | null>(null);
  const [packs, setPacks] = useState<LlmAcceleratorPack[]>([]);
  const [includeAccelerator, setIncludeAccelerator] = useState(true);

  useEffect(() => {
    if (!item) {
      setResult(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setResult(null);
    setIncludeAccelerator(true);
    if (isTauriRuntime()) {
      void tauriClient
        .llmListAcceleratorPacks()
        .then((list) => {
          if (!cancelled) setPacks(list);
        })
        .catch(() => {
          if (!cancelled) setPacks([]);
        });
    }
    void tauriClient
      .preflightRemoteGguf({
        repoId: item.repoId,
        filename: item.filename,
        mirror: item.mirror,
        totalSizeBytes: item.sizeBytes,
        shardCount: item.shardCount,
      })
      .then((res) => {
        if (!cancelled) setResult(res);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [item]);

  return (
    <Modal
      open={item !== null}
      title={t("models.preflightTitle")}
      onClose={onClose}
      closeLabel={t("common.close")}
    >
      {item && (
        <div className="space-y-4">
          <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <div className="font-mono text-sm font-semibold text-[var(--text-primary)]">
                {basenameOf(item.filename)}
              </div>
              <ModelTraitBadges traits={item.traits} />
              {item.isLatestUpdate && (
                <LatestBuildBadge
                  updatedAtMs={item.updatedAtMs}
                  updateSummary={item.updateSummary}
                />
              )}
            </div>
            <div className="mt-1 font-mono tabular-nums text-[var(--text-muted)]">
              {item.repoId} · {formatBytes(item.sizeBytes)}
            </div>
            <VariantUpdateCaption
              updatedAtMs={item.updatedAtMs}
              updateSummary={item.updateSummary}
              indent={false}
            />
          </div>

          {item.isBestForHardware && item.fit.bestReasonCode && (
            <div className="flex items-center gap-2 rounded-xl border border-[var(--accent)]/30 bg-[var(--accent-soft)] p-2.5 text-xs text-[var(--text-primary)]">
              <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <span>
                {t(`models.optimalReasons.${item.fit.bestReasonCode}`, {
                  defaultValue: item.fit.bestReasonCode,
                })}
              </span>
            </div>
          )}

          {(() => {
            const sec = mergeSecurityReports(item.security, result?.security);
            if (!sec) return null;
            return (
              <div className="space-y-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 p-2.5 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <TrustBadge tier={sec.trustTier} />
                    <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                      {sec.publisher}
                    </span>
                  </div>
                  <span className="font-mono text-[10px] text-[var(--text-muted)]">
                    {item.expectedSha256
                      ? t("security.sha256Ready")
                      : t("security.sha256Unavailable")}
                  </span>
                </div>
                {sec.findings.map((f, idx) => (
                  <div
                    key={`${f.code}-${idx}`}
                    className={`flex items-start gap-1.5 text-[11px] ${
                      f.severity === "critical"
                        ? "text-red-700 dark:text-red-300"
                        : f.severity === "warning"
                          ? "text-amber-700 dark:text-amber-300"
                          : "text-[var(--text-muted)]"
                    }`}
                  >
                    {f.severity === "info" ? (
                      <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    ) : (
                      <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    )}
                    <span>{f.detail}</span>
                  </div>
                ))}
                {sec.blockedByDefault && (
                  <div className="text-[11px] font-medium text-red-700 dark:text-red-300">
                    {t("security.blockedHint")}
                  </div>
                )}
              </div>
            );
          })()}

          {loading ? (
            <div className="flex items-center justify-center gap-2 py-8 text-sm text-[var(--text-muted)]">
              <Loader2 className="h-4 w-4 animate-spin" />
              <span>{t("models.preflightLoading")}</span>
            </div>
          ) : result ? (
            <div className="space-y-3">
              {result.exactHeader ? (
                <div className="flex items-center gap-2 rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-2.5 text-xs text-emerald-800 dark:text-emerald-200">
                  <CheckCircle2 className="h-4 w-4 shrink-0" />
                  <span>
                    {t("models.preflightExact", { bytes: formatBytes(result.bytesFetched) })}
                  </span>
                </div>
              ) : (
                <div className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-xs text-amber-800 dark:text-amber-200">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                  <span>
                    {t("models.preflightFallback", { reason: result.fallbackReason ?? "Range" })}
                  </span>
                </div>
              )}

              {result.plan && result.metadata ? (
                <>
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge className={ratingBadgeClass(result.plan.experienceRating)}>
                      {t(`planner.ratings.${result.plan.experienceRating}`)}
                    </Badge>
                    <Badge className="font-mono">{result.metadata.architecture}</Badge>
                    <Badge>
                      {result.metadata.isMoe ? t("models.moeTag") : t("models.denseTag")}
                    </Badge>
                    <Badge>
                      {t("models.layersCount", { count: result.metadata.blockCount })}
                    </Badge>
                    {result.metadata.expertCount !== null && result.metadata.expertCount > 0 && (
                      <Badge>
                        {t("models.expertsCount", {
                          count: result.metadata.expertCount,
                        })}
                      </Badge>
                    )}
                    {result.plan.nCpuMoe !== null && (
                      <Badge className="font-mono">--n-cpu-moe {result.plan.nCpuMoe}</Badge>
                    )}
                    <Badge className="font-mono">-ngl {result.plan.gpuLayers}</Badge>
                  </div>

                  <MemoryTierBar plan={result.plan} />

                  {result.plan.warnings.map((w) => (
                    <div
                      key={w}
                      className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-xs text-amber-800 dark:text-amber-200"
                    >
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                      <span>{t(`planner.warnings.${w}`, { defaultValue: w })}</span>
                    </div>
                  ))}

                  {(() => {
                    const matched = findMatchingPackForMeta(packs, result.metadata);
                    if (!matched || matched.installed) return null;
                    return (
                      <label className="flex cursor-pointer items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 px-3 py-2 text-xs text-[var(--text-primary)]">
                        <input
                          type="checkbox"
                          checked={includeAccelerator}
                          onChange={(e) => setIncludeAccelerator(e.target.checked)}
                          className="accent-[var(--accent)]"
                        />
                        <Zap className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                        <span>
                          {t("models.includeAcceleratorOption", {
                            size: formatBytes(matched.sizeBytes),
                          })}
                        </span>
                      </label>
                    );
                  })()}
                </>
              ) : (
                <div className="flex flex-wrap items-center gap-2">
                  <Badge className={ratingBadgeClass(result.l1Estimate.rating)}>
                    {t(`planner.ratings.${result.l1Estimate.rating}`)}
                  </Badge>
                  <Badge>{t("models.fitScore", { score: result.l1Estimate.fitScore })}</Badge>
                </div>
              )}
            </div>
          ) : null}

          <div className="flex justify-end gap-2 border-t border-[var(--border-subtle)] pt-3">
            <Button size="sm" onClick={onClose}>
              {t("common.close")}
            </Button>
            {activeDownload && onGoToDownloads ? (
              <ActiveDownloadButton
                state={activeDownload}
                showQueueHint
                onClick={onGoToDownloads}
              />
            ) : (
              (() => {
                const mergedSec = mergeSecurityReports(item.security, result?.security);
                const isBlocked = Boolean(mergedSec?.blockedByDefault);
                return (
                  <Button
                    size="sm"
                    variant={isBlocked ? "secondary" : "primary"}
                    disabled={isBlocked}
                    onClick={() => {
                      onConfirmDownload(item, includeAccelerator);
                      onClose();
                    }}
                  >
                    <Download className="h-3.5 w-3.5" />
                    {isBlocked ? t("security.blockedShort") : t("common.download")}
                  </Button>
                );
              })()
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
