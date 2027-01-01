import { Clock, Sparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "./Badge";
import { InfoTooltip } from "./InfoTooltip";
import {
  describeRelativeUpdate,
  formatIsoDate,
  isRecentlyUpdated,
} from "@/core/utils/freshness";

interface RepoFreshnessMetaProps {
  updatedAtMs: number | null | undefined;
}

export function RepoFreshnessMeta({ updatedAtMs }: RepoFreshnessMetaProps) {
  const { t } = useTranslation();
  const desc = describeRelativeUpdate(updatedAtMs);
  if (!desc) return null;

  const recent = isRecentlyUpdated(updatedAtMs);
  const relText =
    desc.kind === "today"
      ? t("models.freshness.updatedToday")
      : desc.kind === "days"
        ? t("models.freshness.updatedDaysAgo", { days: desc.days })
        : t("models.freshness.updatedOnDate", { date: desc.isoDate });

  return (
    <>
      {recent && (
        <InfoTooltip
          title={t("models.freshness.recentlyUpdatedTitle")}
          body={t("models.freshness.recentlyUpdatedDesc", { date: desc.isoDate })}
        >
          <Badge className="cursor-help border-sky-500/30 bg-sky-500/10 text-sky-700 dark:text-sky-300">
            <Sparkles className="mr-1 h-3 w-3 shrink-0" />
            {t("models.freshness.recentlyUpdated")}
          </Badge>
        </InfoTooltip>
      )}
      <span
        title={desc.isoDate}
        className="inline-flex items-center gap-1 whitespace-nowrap text-xs tabular-nums text-[var(--text-muted)]"
      >
        <Clock className="h-3 w-3 shrink-0" />
        <span>{relText}</span>
      </span>
    </>
  );
}

interface LatestBuildBadgeProps {
  updatedAtMs?: number | null;
  updateSummary?: string | null;
}

export function LatestBuildBadge({ updatedAtMs, updateSummary }: LatestBuildBadgeProps) {
  const { t } = useTranslation();
  const dateStr = formatIsoDate(updatedAtMs);
  const detailParts = [dateStr, updateSummary].filter(Boolean).join(" · ");
  const body = detailParts
    ? `${t("models.freshness.latestBuildDesc")} (${detailParts})`
    : t("models.freshness.latestBuildDesc");

  return (
    <InfoTooltip title={t("models.freshness.latestBuildTitle")} body={body}>
      <Badge className="shrink-0 cursor-help border-sky-500/30 bg-sky-500/10 text-[10px] text-sky-700 dark:text-sky-300">
        <Sparkles className="mr-1 h-2.5 w-2.5 shrink-0" />
        {t("models.freshness.latestBuild")}
      </Badge>
    </InfoTooltip>
  );
}

interface VariantUpdateCaptionProps {
  updatedAtMs?: number | null;
  updateSummary?: string | null;
  indent?: boolean;
}

export function VariantUpdateCaption({
  updatedAtMs,
  updateSummary,
  indent = true,
}: VariantUpdateCaptionProps) {
  const dateStr = formatIsoDate(updatedAtMs);
  const summary = updateSummary?.trim() || null;
  if (!dateStr && !summary) return null;

  const fullText = [dateStr, summary].filter(Boolean).join(" · ");
  return (
    <div
      title={fullText}
      className={`mt-0.5 truncate text-[11px] leading-snug text-[var(--text-muted)] ${
        indent ? "pl-5" : ""
      }`}
    >
      {dateStr && <span className="font-mono tabular-nums">{dateStr}</span>}
      {dateStr && summary && <span className="mx-1">·</span>}
      {summary && <span>{summary}</span>}
    </div>
  );
}
