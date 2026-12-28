import { useTranslation } from "react-i18next";
import { Download, Loader2, Trash2, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { TrustBadge } from "@/core/components/TrustBadge";
import type { StudioAcceleratorPack, StudioJobProgressEvent } from "@/core/types/ipc";
import { formatBytesCompact } from "@/features/studio/studioUtils";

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
  const visible = packs.filter((p) => p.domain === domain);
  if (visible.length === 0) return null;

  return (
    <Card className="p-0! overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
        <div className="flex items-center gap-2">
          <Zap className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-semibold">{t("studio.accelerators.title")}</h3>
          <Badge className="border-emerald-500/25 bg-emerald-500/10 text-[10px] text-emerald-700 dark:text-emerald-300">
            {t("studio.accelerators.sha256Badge")}
          </Badge>
        </div>
        <span className="text-[11px] text-[var(--text-muted)]">
          {t("studio.accelerators.subtitle")}
        </span>
      </div>

      <div className="divide-y divide-[var(--border-subtle)]">
        {visible.map((pack) => {
          const isInstalling = installingPackId === pack.id;
          return (
            <div
              key={pack.id}
              className="flex flex-wrap items-center justify-between gap-3 px-5 py-3 text-xs transition hover:bg-[var(--bg-muted)]/40"
            >
              <div className="min-w-0 flex-1 space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                    {pack.displayName}
                  </span>
                  <TrustBadge tier={pack.trustTier} />
                  <Badge className="border-[var(--accent)]/30 bg-[var(--accent-soft)] font-mono text-[10px] text-[var(--accent)]">
                    {pack.speedupHint}
                  </Badge>
                  <span className="font-mono tabular-nums text-[var(--text-muted)]">
                    {formatBytesCompact(Number(pack.totalSizeBytes))}
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-muted)]">
                  <span className="font-mono">{pack.publisher}</span>
                  <span>·</span>
                  <span className="font-mono">{pack.targetFamily}</span>
                  <span>·</span>
                  <span>
                    {t("studio.accelerators.meta", {
                      steps: pack.recommendedSteps,
                      cfg: pack.recommendedCfg,
                    })}
                  </span>
                  {pack.files.length > 1 && (
                    <>
                      <span>·</span>
                      <span>{t("studio.accelerators.dualExpert")}</span>
                    </>
                  )}
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-2">
                {isInstalling ? (
                  <div className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1.5 text-xs text-[var(--text-secondary)]">
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    <span className="tabular-nums">
                      {busyJob?.phase === "verifying_sha256"
                        ? t("studio.accelerators.verifying")
                        : `${busyJob?.percent ?? 0}%`}
                    </span>
                  </div>
                ) : pack.installed ? (
                  <>
                    <Badge className="border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300">
                      {t("studio.accelerators.installed")}
                    </Badge>
                    <Button variant="ghost" size="sm" onClick={() => onRemove(pack.id)}>
                      <Trash2 className="h-3.5 w-3.5 text-red-500" />
                      <span>{t("common.remove")}</span>
                    </Button>
                  </>
                ) : (
                  <Button variant="primary" size="sm" onClick={() => onInstall(pack.id)}>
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
