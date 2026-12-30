import { useTranslation } from "react-i18next";
import { Lock } from "lucide-react";
import type { PolicySourceTier } from "@/core/types/ipc";

interface PolicyManagedBadgeProps {
  source?: PolicySourceTier;
  className?: string;
}

export function PolicyManagedBadge({ source, className = "" }: PolicyManagedBadgeProps) {
  const { t } = useTranslation();
  const label =
    source === "os_group_policy"
      ? t("governance.managedByGpo")
      : t("governance.managedByPolicy");

  return (
    <span
      className={`inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--text-secondary)] ${className}`}
    >
      <Lock className="h-2.5 w-2.5 shrink-0 text-[var(--text-muted)]" />
      <span>{label}</span>
    </span>
  );
}
