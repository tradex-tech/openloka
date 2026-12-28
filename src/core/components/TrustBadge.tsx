import { useTranslation } from "react-i18next";
import { Shield, ShieldBan, ShieldCheck } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import type { TrustTier } from "@/core/types/ipc";

interface TrustBadgeProps {
  tier: TrustTier;
  className?: string;
}

export function TrustBadge({ tier, className = "" }: TrustBadgeProps) {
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
    return (
      <Badge
        className={`inline-flex items-center gap-1 border-red-500/40 bg-red-500/15 text-red-700 dark:text-red-300 ${className}`}
      >
        <ShieldBan className="h-3 w-3 shrink-0" />
        <span>{t("security.tiers.high_risk")}</span>
      </Badge>
    );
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
