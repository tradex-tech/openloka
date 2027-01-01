import { useTranslation } from "react-i18next";
import { Shield, ShieldBan, ShieldCheck } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import type { AuditFinding, TrustTier } from "@/core/types/ipc";

interface TrustBadgeProps {
  tier: TrustTier;
  findings?: ReadonlyArray<AuditFinding>;
  className?: string;
}

export function TrustBadge({ tier, findings, className = "" }: TrustBadgeProps) {
  const { t } = useTranslation();

  if (tier === "verified") {
    return (
      <Badge
        className={`inline-flex items-center gap-1 border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 ${className}`}
      >
        <ShieldCheck className="h-3 w-3 shrink-0" />
        <span>{t("security.tiers.verified")}</span>
      </Badge>
    );
  }

  if (tier === "high_risk") {
    const actionable = findings?.filter((f) => f.severity !== "info") ?? [];
    const badge = (
      <Badge
        className={`inline-flex items-center gap-1 border-red-500/40 bg-red-500/15 text-red-700 dark:text-red-300 ${
          actionable.length > 0 ? "cursor-help" : ""
        } ${className}`}
      >
        <ShieldBan className="h-3 w-3 shrink-0" />
        <span>{t("security.tiers.high_risk")}</span>
      </Badge>
    );
    if (actionable.length > 0) {
      return (
        <InfoTooltip
          title={t("security.tiers.high_risk")}
          body={actionable.map((f) => f.detail).join(" · ")}
        >
          {badge}
        </InfoTooltip>
      );
    }
    return badge;
  }

  return (
    <Badge
      className={`inline-flex items-center gap-1 border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] ${className}`}
    >
      <Shield className="h-3 w-3 shrink-0" />
      <span>{t("security.tiers.community")}</span>
    </Badge>
  );
}
