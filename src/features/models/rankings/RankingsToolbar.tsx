import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Award, ExternalLink, Loader2, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import type { RankingsSnapshot, StudioModelCapability } from "@/core/types/ipc";
import type { HardwareScope } from "./useRankingsFilter";

export function RankingsLoadingCard() {
  const { t } = useTranslation();
  return (
    <Card>
      <div className="flex items-center justify-center gap-2 py-10 text-sm text-[var(--text-muted)]">
        <Loader2 className="h-4 w-4 animate-spin" />
        <span>{t("common.loading")}</span>
      </div>
    </Card>
  );
}

interface RankingsToolbarProps<TSort extends string> {
  title: string;
  count: number;
  scope: HardwareScope;
  onChangeScope: (scope: HardwareScope) => void;
  sortBy: TSort;
  sortOptions: readonly { key: TSort; label: string }[];
  onChangeSortBy: (sort: TSort) => void;
  showClosed: boolean;
  onChangeShowClosed: (show: boolean) => void;
  extraFilterSlot?: ReactNode;
}

export function RankingsToolbar<TSort extends string>({
  title,
  count,
  scope,
  onChangeScope,
  sortBy,
  sortOptions,
  onChangeSortBy,
  showClosed,
  onChangeShowClosed,
  extraFilterSlot,
}: RankingsToolbarProps<TSort>) {
  const { t } = useTranslation();
  return (
    <div className="space-y-3 border-b border-[var(--border-subtle)] px-5 py-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Award className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-semibold text-[var(--text-primary)]">{title}</h3>
          <Badge>{count}</Badge>
        </div>

        <div className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5 text-[11px]">
          {(["fast_smooth", "include_slow", "all"] as const).map((s) => (
            <button
              key={s}
              type="button"
              onClick={() => onChangeScope(s)}
              className={`rounded-full px-3 py-1 font-medium whitespace-nowrap transition cursor-pointer ${
                scope === s
                  ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t(`rankings.scope.${s}`)}
            </button>
          ))}
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {sortOptions.map((opt) => (
              <button
                key={opt.key}
                type="button"
                onClick={() => onChangeSortBy(opt.key)}
                className={`rounded-full border px-3 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                  sortBy === opt.key
                    ? "border-transparent bg-[var(--cta)] text-[var(--on-cta)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>
          {extraFilterSlot}
        </div>

        <label className="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer">
          <input
            type="checkbox"
            checked={showClosed}
            onChange={(e) => onChangeShowClosed(e.target.checked)}
            className="accent-[var(--accent)]"
          />
          <span>{t("rankings.showClosed")}</span>
        </label>
      </div>
    </div>
  );
}

export function ImageCapabilityFilterPills({
  capFilter,
  onChangeCapFilter,
}: {
  capFilter: "all" | StudioModelCapability;
  onChangeCapFilter: (cap: "all" | StudioModelCapability) => void;
}) {
  const { t } = useTranslation();
  return (
    <>
      <span
        aria-hidden="true"
        className="hidden h-4 w-px bg-[var(--border-subtle)] sm:inline-block"
      />
      <div className="inline-flex items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5 text-[11px]">
        {(["all", "t2i", "edit", "hybrid"] as const).map((cap) => (
          <button
            key={cap}
            type="button"
            onClick={() => onChangeCapFilter(cap)}
            className={`rounded-full px-2.5 py-0.5 font-medium whitespace-nowrap transition cursor-pointer ${
              capFilter === cap
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            }`}
          >
            {cap === "all" ? t("studio.library.allMedia") : t(`studio.capability.${cap}`)}
          </button>
        ))}
      </div>
    </>
  );
}

export function RankingsEmptyScope({
  scope,
  onExpandScope,
}: {
  scope: HardwareScope;
  onExpandScope: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col items-center justify-center gap-3 py-10 text-center">
      <p className="text-sm text-[var(--text-muted)]">{t("rankings.emptyScope")}</p>
      {scope === "fast_smooth" && (
        <Button size="sm" variant="secondary" onClick={onExpandScope}>
          {t("rankings.scope.include_slow")}
        </Button>
      )}
    </div>
  );
}

export function RankingsFooter({
  snapshot,
  refreshing,
  onRefresh,
}: {
  snapshot: RankingsSnapshot;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-muted)]/35 px-5 py-2.5 text-[11px] text-[var(--text-muted)]">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span>{t("rankings.sourcesLabel")}:</span>
        {snapshot.sources.map((src) => (
          <a
            key={src.id}
            href={src.url}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 hover:text-[var(--accent)] hover:underline"
          >
            {src.name}
            <ExternalLink className="h-2.5 w-2.5" />
          </a>
        ))}
        <span className="tabular-nums">
          {t("rankings.updatedAt", { date: snapshot.updatedAt })}
        </span>
      </div>

      <button
        type="button"
        onClick={onRefresh}
        disabled={refreshing}
        className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:text-[var(--text-primary)] disabled:opacity-50 cursor-pointer"
      >
        <RefreshCw className={`h-3 w-3 ${refreshing ? "animate-spin" : ""}`} />
        {t("rankings.refreshBtn")}
      </button>
    </div>
  );
}
