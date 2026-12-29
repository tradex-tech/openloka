import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Download, Gauge, Loader2, ShieldAlert, ShieldCheck, Trash2, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { TrustBadge } from "@/core/components/TrustBadge";
import type {
  LlmSpeculativeGateVerdict,
  StudioAcceleratorPack,
  StudioJobProgressEvent,
  TrustTier,
} from "@/core/types/ipc";
import { formatBytesCompact } from "@/features/studio/studioUtils";

export interface NormalizedAcceleratorItem {
  id: string;
  displayName: string;
  trustTier: TrustTier;
  speedupHint: string;
  sizeBytes: number;
  publisher: string;
  targetLabel: string;
  metaLabel: string;
  extraMetaLabel?: string | null;
  installed: boolean;
  verdict?: LlmSpeculativeGateVerdict | null;
  verifyingGate?: boolean;
  canVerifyGate?: boolean;
  targetSelectorSlot?: ReactNode;
  onVerifyGate?: () => void;
}

interface UnifiedAcceleratorPacksCardProps {
  title: string;
  subtitle: string;
  extraHeaderBadge?: string | null;
  items: NormalizedAcceleratorItem[];
  installingPackId: string | null;
  installProgressPercent?: number;
  isVerifyingSha256?: boolean;
  onInstall: (packId: string) => void;
  onRemove: (packId: string) => void;
}

export function UnifiedAcceleratorPacksCard({
  title,
  subtitle,
  extraHeaderBadge,
  items,
  installingPackId,
  installProgressPercent = 0,
  isVerifyingSha256 = false,
  onInstall,
  onRemove,
}: UnifiedAcceleratorPacksCardProps) {
  const { t } = useTranslation();
  if (items.length === 0) return null;

  return (
    <Card className="p-0! overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
        <div className="flex flex-wrap items-center gap-2">
          <Zap className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-semibold">{title}</h3>
          <Badge className="border-emerald-500/25 bg-emerald-500/10 text-[10px] text-emerald-700 dark:text-emerald-300">
            {t("studio.accelerators.sha256Badge")}
          </Badge>
          {extraHeaderBadge && (
            <Badge className="border-[var(--accent)]/25 bg-[var(--accent-soft)] text-[10px] text-[var(--accent)]">
              {extraHeaderBadge}
            </Badge>
          )}
        </div>
        <span className="text-[11px] text-[var(--text-muted)]">{subtitle}</span>
      </div>

      <div className="divide-y divide-[var(--border-subtle)]">
        {items.map((item) => {
          const isInstalling = installingPackId === item.id;
          return (
            <div
              key={item.id}
              className="flex flex-wrap items-center justify-between gap-3 px-5 py-3 text-xs transition hover:bg-[var(--bg-muted)]/40"
            >
              <div className="min-w-0 flex-1 space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                    {item.displayName}
                  </span>
                  <TrustBadge tier={item.trustTier} />
                  <Badge className="border-[var(--accent)]/30 bg-[var(--accent-soft)] font-mono text-[10px] text-[var(--accent)]">
                    {item.speedupHint}
                  </Badge>
                  <span className="font-mono tabular-nums text-[var(--text-muted)]">
                    {formatBytesCompact(item.sizeBytes)}
                  </span>
                  {item.verdict && (
                    item.verdict.passed ? (
                      <Badge className="border-emerald-500/30 bg-emerald-500/12 text-[10px] text-emerald-700 dark:text-emerald-300">
                        <ShieldCheck className="mr-1 h-3 w-3" />
                        {t("llmAccelerators.gatePassedBadge", {
                          ratio: item.verdict.speedupRatio.toFixed(2),
                          tps: item.verdict.speculativeDecodeTps.toFixed(1),
                        })}
                      </Badge>
                    ) : (
                      <Badge className="border-amber-500/35 bg-amber-500/12 text-[10px] text-amber-800 dark:text-amber-300">
                        <ShieldAlert className="mr-1 h-3 w-3" />
                        {t("llmAccelerators.gateBlockedBadge", {
                          ratio: item.verdict.speedupRatio.toFixed(2),
                        })}
                      </Badge>
                    )
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-muted)]">
                  <span className="font-mono">{item.publisher}</span>
                  <span>·</span>
                  <span className="font-mono">{item.targetLabel}</span>
                  <span>·</span>
                  <span>{item.metaLabel}</span>
                  {item.extraMetaLabel && (
                    <>
                      <span>·</span>
                      <span>{item.extraMetaLabel}</span>
                    </>
                  )}
                </div>
              </div>

              <div className="flex shrink-0 flex-wrap items-center gap-2">
                {item.targetSelectorSlot}
                {item.installed && item.canVerifyGate && item.onVerifyGate && (
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={Boolean(item.verifyingGate)}
                    onClick={item.onVerifyGate}
                  >
                    {item.verifyingGate ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Gauge className="h-3.5 w-3.5" />
                    )}
                    <span>
                      {item.verifyingGate
                        ? t("llmAccelerators.verifyingSpeedBtn")
                        : t("llmAccelerators.verifySpeedBtn")}
                    </span>
                  </Button>
                )}

                {isInstalling ? (
                  <div className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1.5 text-xs text-[var(--text-secondary)]">
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    <span className="tabular-nums">
                      {isVerifyingSha256
                        ? t("studio.accelerators.verifying")
                        : `${installProgressPercent}%`}
                    </span>
                  </div>
                ) : item.installed ? (
                  <>
                    <Badge className="border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300">
                      {t("studio.accelerators.installed")}
                    </Badge>
                    <Button variant="ghost" size="sm" onClick={() => onRemove(item.id)}>
                      <Trash2 className="h-3.5 w-3.5 text-red-500" />
                      <span>{t("common.remove")}</span>
                    </Button>
                  </>
                ) : (
                  <Button variant="primary" size="sm" onClick={() => onInstall(item.id)}>
                    <Download className="h-3.5 w-3.5" />
                    <span>{t("studio.accelerators.installBtn")}</span>
                  </Button>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </Card>
  );
}

interface AcceleratorPacksCardProps {
  packs: StudioAcceleratorPack[];
  domain: "image" | "video";
  installingPackId: string | null;
  busyJob: StudioJobProgressEvent | null;
  onInstall: (packId: string) => void;
  onRemove: (packId: string) => void;
}

export function AcceleratorPacksCard({
  packs,
  domain,
  installingPackId,
  busyJob,
  onInstall,
  onRemove,
}: AcceleratorPacksCardProps) {
  const { t } = useTranslation();
  const items: NormalizedAcceleratorItem[] = packs
    .filter((p) => p.domain === domain)
    .map((pack) => ({
      id: pack.id,
      displayName: pack.displayName,
      trustTier: pack.trustTier,
      speedupHint: pack.speedupHint,
      sizeBytes: Number(pack.totalSizeBytes),
      publisher: pack.publisher,
      targetLabel: pack.targetFamily,
      metaLabel: t("studio.accelerators.meta", {
        steps: pack.recommendedSteps,
        cfg: pack.recommendedCfg,
      }),
      extraMetaLabel: pack.files.length > 1 ? t("studio.accelerators.dualExpert") : null,
      installed: pack.installed,
    }));

  return (
    <UnifiedAcceleratorPacksCard
      title={t("studio.accelerators.title")}
      subtitle={t("studio.accelerators.subtitle")}
      items={items}
      installingPackId={installingPackId}
      installProgressPercent={busyJob?.percent ?? 0}
      isVerifyingSha256={busyJob?.phase === "verifying_sha256"}
      onInstall={onInstall}
      onRemove={onRemove}
    />
  );
}
