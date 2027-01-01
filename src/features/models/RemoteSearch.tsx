import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp, Download, Eye, Search, Star, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import { ArchBadge, HelpIconTooltip, QuantBadge } from "@/core/components/QuantBadge";
import { SelectPopover } from "@/core/components/SelectPopover";
import { FitFilterTabs } from "@/core/components/FitFilterTabs";
import {
  LatestBuildBadge,
  RepoFreshnessMeta,
  VariantUpdateCaption,
} from "@/core/components/FreshnessBadge";
import { ModelTraitBadges } from "@/core/components/ModelTraitBadges";
import { TrustBadge } from "@/core/components/TrustBadge";
import { formatGiB, ratingBadgeClass } from "@/core/components/format";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  DownloadTask,
  MirrorId,
  RemoteFitFilter,
  RemoteModelResult,
  RemoteSortBy,
} from "@/core/types/ipc";
import { useAppStore } from "@/features/settings/useAppStore";
import { ActiveDownloadButton, findActiveLlmTask } from "./downloadMatch";
import { LlmRankingsBoard } from "./ModelRankingsBoard";
import { basenameOf, formatDownloads, groupRemoteResultsByRepo } from "./groupResults";

interface RemoteSearchProps {
  activeDownloads?: DownloadTask[];
  onGoToDownloads?: () => void;
  onPreview: (item: RemoteModelResult) => void;
  onDownload: (item: RemoteModelResult) => void;
  onLaunchModel?: (modelId: string) => void;
}

export function RemoteSearch({
  activeDownloads = [],
  onGoToDownloads,
  onPreview,
  onDownload,
  onLaunchModel,
}: RemoteSearchProps) {
  const { t } = useTranslation();
  const defaultMirror = useAppStore((s) => s.defaultMirror);

  const [mirror, setMirror] = useState<MirrorId>(defaultMirror);
  const [sortBy, setSortBy] = useState<RemoteSortBy>("best_fit");
  const [query, setQuery] = useState("");
  const [lastQuery, setLastQuery] = useState("");
  const [fitFilter, setFitFilter] = useState<RemoteFitFilter>("runnable");
  const [hideDegraded, setHideDegraded] = useState(true);
  const [searching, setSearching] = useState(false);
  const [results, setResults] = useState<RemoteModelResult[]>([]);
  const [expandedRepos, setExpandedRepos] = useState<Record<string, boolean>>({});
  const [hasSearched, setHasSearched] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const groups = useMemo(() => groupRemoteResultsByRepo(results, sortBy), [results, sortBy]);

  const runSearch = async (opts?: {
    query?: string;
    mirror?: MirrorId;
    sortBy?: RemoteSortBy;
    fitFilter?: RemoteFitFilter;
    hideDegraded?: boolean;
  }) => {
    const q = (opts?.query ?? query).trim();
    if (!q) return;
    const nextMirror = opts?.mirror ?? mirror;
    const nextSortBy = opts?.sortBy ?? sortBy;
    const nextFitFilter = opts?.fitFilter ?? fitFilter;
    const nextHideDegraded = opts?.hideDegraded ?? hideDegraded;

    if (opts?.query !== undefined) setQuery(opts.query);
    setLastQuery(q);
    setSearching(true);
    setError(null);
    setHasSearched(true);
    try {
      const list = await tauriClient.searchRemoteModels({
        query: q,
        mirror: nextMirror,
        limit: 8,
        fitFilter: nextFitFilter,
        hideDegraded: nextHideDegraded,
        sortBy: nextSortBy,
      });
      setResults(list);
      setExpandedRepos({});
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_NETWORK"),
      );
      setResults([]);
    } finally {
      setSearching(false);
    }
  };

  const toggleExpand = (repoId: string) => {
    setExpandedRepos((prev) => ({ ...prev, [repoId]: !prev[repoId] }));
  };

  const renderVariantRow = (item: RemoteModelResult, featured: boolean) => (
    <tr
      key={`${item.repoId}/${item.filename}`}
      className={`transition hover:bg-[var(--bg-muted)]/45 ${
        featured && item.isBestForHardware ? "bg-[var(--accent-soft)]/50" : ""
      }`}
    >
      <td className="px-5 py-3 text-left">
        <div className="flex min-w-0 items-center gap-1.5">
          {item.isBestForHardware ? (
            <span title={t("models.bestMatch")} className="shrink-0">
              <Star className="h-3.5 w-3.5 fill-[var(--accent)] text-[var(--accent)]" />
            </span>
          ) : (
            <span className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          )}
          <span
            title={item.filename}
            className="truncate font-mono text-xs font-semibold text-[var(--text-primary)]"
          >
            {basenameOf(item.filename)}
          </span>
          {item.isLatestUpdate && (
            <LatestBuildBadge
              updatedAtMs={item.updatedAtMs}
              updateSummary={item.updateSummary}
            />
          )}
        </div>
        <VariantUpdateCaption
          updatedAtMs={item.updatedAtMs}
          updateSummary={item.updateSummary}
        />
      </td>

      <td className="whitespace-nowrap px-3.5 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {formatGiB(item.sizeBytes)}
        {item.shardCount > 1 && (
          <span className="ml-1 text-[10px] text-[var(--text-muted)]">×{item.shardCount}</span>
        )}
      </td>

      <td className="whitespace-nowrap px-3.5 py-3 text-left">
        <QuantBadge label={item.quantLabel} tier={item.quantQualityTier} />
      </td>

      <td className="whitespace-nowrap px-3.5 py-3 text-left">
        {(() => {
          const isStretch =
            item.fit.rating === "usable_slow" &&
            item.fit.reasonCode === "HINT_STRETCH_RAM_OR_MMAP";
          const titleKey =
            item.fit.rating === "fast"
              ? "models.ratingHelp.fastTitle"
              : item.fit.rating === "smooth"
                ? "models.ratingHelp.smoothTitle"
                : item.fit.rating === "usable_slow"
                  ? "models.ratingHelp.usableSlowTitle"
                  : item.fit.rating === "nvme_stretch"
                    ? "models.ratingHelp.nvmeStretchTitle"
                    : "models.ratingHelp.notRecommendedTitle";
          const bodyKey =
            item.fit.rating === "fast"
              ? "models.ratingHelp.fastBody"
              : item.fit.rating === "smooth"
                ? "models.ratingHelp.smoothBody"
                : item.fit.rating === "usable_slow"
                  ? isStretch
                    ? "models.ratingHelp.usableSlowStretchBody"
                    : "models.ratingHelp.usableSlowBody"
                  : item.fit.rating === "nvme_stretch"
                    ? "models.ratingHelp.nvmeStretchBody"
                    : "models.ratingHelp.notRecommendedBody";
          return (
            <InfoTooltip title={t(titleKey)} body={t(bodyKey)}>
              <Badge className={`${ratingBadgeClass(item.fit.rating)} cursor-help`}>
                {t(`planner.ratings.${item.fit.rating}`)}
              </Badge>
            </InfoTooltip>
          );
        })()}
      </td>

      <td className="whitespace-nowrap px-3.5 py-3 text-left">
        <div className="inline-flex items-center gap-1.5">
          <span className="font-mono text-xs font-semibold tabular-nums text-[var(--text-primary)]">
            {item.fit.fitScore}
          </span>
          {item.fit.isLikelyMoe && <ArchBadge isMoe />}
        </div>
      </td>

      <td className="whitespace-nowrap px-5 py-3 text-right">
        <div className="inline-flex flex-nowrap items-center justify-end gap-1.5">
          <Button
            size="sm"
            title={t("models.preflightBtn")}
            onClick={() => onPreview(item)}
          >
            <Eye className="h-3.5 w-3.5" />
            {t("models.preflightShort")}
          </Button>
          {(() => {
            const active = findActiveLlmTask(activeDownloads, item.repoId, item.filename);
            if (active && onGoToDownloads) {
              return <ActiveDownloadButton state={active} onClick={onGoToDownloads} />;
            }
            return (
              <Button
                variant={item.security?.blockedByDefault ? "secondary" : "primary"}
                size="sm"
                disabled={Boolean(item.security?.blockedByDefault)}
                title={
                  item.security?.blockedByDefault
                    ? item.security.findings.find((f) => f.severity === "critical")?.detail ??
                      t("security.blockedHint")
                    : undefined
                }
                onClick={() => onDownload(item)}
              >
                <Download className="h-3.5 w-3.5" />
                {item.security?.blockedByDefault
                  ? t("security.blockedShort")
                  : t("common.download")}
              </Button>
            );
          })()}
        </div>
      </td>
    </tr>
  );

  return (
    <div className="space-y-4">
      <Card className="space-y-3 p-4">
        <div className="flex flex-col gap-2 sm:flex-row">
          <SelectPopover
            variant="field"
            value={mirror}
            ariaLabel={t("models.mirror")}
            className="sm:w-36 shrink-0"
            options={[
              { value: "huggingface", label: "HuggingFace" },
              { value: "hf-mirror", label: "hf-mirror" },
              { value: "modelscope", label: "ModelScope" },
            ]}
            onChange={(val) => {
              const next = val as MirrorId;
              setMirror(next);
              if (lastQuery) void runSearch({ query: lastQuery, mirror: next });
            }}
          />
          <SelectPopover
            variant="field"
            value={sortBy}
            ariaLabel={t("models.sortBy")}
            className="sm:w-40 shrink-0"
            options={[
              { value: "best_fit", label: t("models.sort.bestFit") },
              { value: "recent", label: t("models.sort.recent") },
              { value: "downloads", label: t("models.sort.downloads") },
            ]}
            onChange={(val) => {
              const next = val as RemoteSortBy;
              setSortBy(next);
              if (lastQuery) void runSearch({ query: lastQuery, sortBy: next });
            }}
          />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void runSearch();
            }}
            placeholder={t("models.searchPlaceholder")}
            className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2 text-sm outline-none focus:border-[var(--accent)]"
          />
          <Button variant="primary" disabled={searching} onClick={() => void runSearch()}>
            <Search className="h-4 w-4" />
            {searching ? t("models.searching") : t("models.searchBtn")}
          </Button>
        </div>

        {/* Search-only fit filters (hidden while viewing Rankings Board to keep top card single-row) */}
        {hasSearched && (
          <div className="flex flex-wrap items-center justify-between gap-3 pt-1 text-xs text-[var(--text-secondary)]">
            <div className="flex flex-wrap items-center gap-4">
              <FitFilterTabs
                value={fitFilter}
                onChange={(next) => {
                  setFitFilter(next);
                  if (lastQuery) void runSearch({ query: lastQuery, fitFilter: next });
                }}
              />
              <label className="inline-flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={hideDegraded}
                  onChange={(e) => {
                    const checked = e.target.checked;
                    setHideDegraded(checked);
                    if (lastQuery) void runSearch({ query: lastQuery, hideDegraded: checked });
                  }}
                  className="accent-[var(--accent)]"
                />
                <span>{t("models.hideDegraded")}</span>
              </label>
            </div>
            <button
              type="button"
              onClick={() => {
                setHasSearched(false);
                setQuery("");
                setLastQuery("");
                setResults([]);
                setError(null);
              }}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-3 w-3" />
              {t("rankings.backToBoard")}
            </button>
          </div>
        )}

        {error && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {error}
          </div>
        )}
      </Card>

      <div className="space-y-3">
        {!hasSearched ? (
          <LlmRankingsBoard
            mirror={mirror}
            activeDownloads={activeDownloads}
            onGoToDownloads={onGoToDownloads}
            onPreview={onPreview}
            onDownload={onDownload}
            onLaunchModel={onLaunchModel}
          />
        ) : groups.length === 0 ? (
          <Card>
            <div className="flex flex-col items-center justify-center gap-3 py-8 text-center">
              <p className="max-w-lg text-sm text-[var(--text-muted)]">
                {searching
                  ? t("models.searching")
                  : fitFilter === "fast_smooth"
                    ? t("models.noFastSmoothHint")
                    : fitFilter === "runnable"
                      ? t("models.noRunnableHint")
                      : t("models.noRemoteResults")}
              </p>
              {!searching && fitFilter === "fast_smooth" && (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setFitFilter("runnable");
                    if (lastQuery) void runSearch({ query: lastQuery, fitFilter: "runnable" });
                  }}
                >
                  {t("models.switchToRunnable")}
                </Button>
              )}
              {!searching && fitFilter === "runnable" && (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setFitFilter("all");
                    if (lastQuery) void runSearch({ query: lastQuery, fitFilter: "all" });
                  }}
                >
                  {t("models.switchToAllVersions")}
                </Button>
              )}
            </div>
          </Card>
        ) : (
          groups.map((group) => {
            const expanded = Boolean(expandedRepos[group.repoId]);
            const extraVariants = group.variants.slice(1);
            const visibleRows = expanded ? group.variants : [group.bestItem];
            return (
              <Card key={group.repoId} className="overflow-hidden p-0!">
                {/* Repo header */}
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    {group.author && (
                      <Badge className="font-mono text-[11px]">{group.author}</Badge>
                    )}
                    {group.bestItem.security && (
                      <TrustBadge
                        tier={group.bestItem.security.trustTier}
                        findings={group.bestItem.security.findings}
                      />
                    )}
                    <ModelTraitBadges traits={group.bestItem.traits} />
                    <h3 className="truncate text-sm font-semibold text-[var(--text-primary)]">
                      {group.repoName}
                    </h3>
                    <RepoFreshnessMeta updatedAtMs={group.repoUpdatedAtMs} />
                    <span className="whitespace-nowrap text-xs tabular-nums text-[var(--text-muted)]">
                      {t("models.downloadsCount", { count: formatDownloads(group.downloads) })}
                    </span>
                    <Badge>{t("models.variantCount", { count: group.variants.length })}</Badge>
                  </div>

                  {extraVariants.length > 0 && (
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => toggleExpand(group.repoId)}
                    >
                      {expanded ? (
                        <ChevronUp className="h-3.5 w-3.5" />
                      ) : (
                        <ChevronDown className="h-3.5 w-3.5" />
                      )}
                      {expanded
                        ? t("models.hideVariants")
                        : t("models.showAllVariants", { count: group.variants.length })}
                    </Button>
                  )}
                </div>

                {/* Horizontally aligned single-row variant table */}
                <div className="overflow-x-auto">
                  <table className="w-full min-w-[820px] table-fixed border-collapse text-xs">
                    <colgroup>
                      <col />
                      <col className="w-[100px]" />
                      <col className="w-[136px]" />
                      <col className="w-[124px]" />
                      <col className="w-[116px]" />
                      <col className="w-[196px]" />
                    </colgroup>
                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                      <tr>
                        <th className="px-5 py-2.5 text-left font-medium">
                          {t("models.colVersion")}
                        </th>
                        <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                          {t("models.colSize")}
                        </th>
                        <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                          <span className="inline-flex items-center gap-1">
                            {t("models.colQuant")}
                            <HelpIconTooltip
                              title={t("models.quantHelp.headerTitle")}
                              body={t("models.quantHelp.headerBody")}
                            />
                          </span>
                        </th>
                        <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                          <span className="inline-flex items-center gap-1">
                            {t("models.colRating")}
                            <HelpIconTooltip
                              title={t("models.ratingHelp.headerTitle")}
                              body={t("models.ratingHelp.headerBody")}
                            />
                          </span>
                        </th>
                        <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                          {t("models.colFit")}
                        </th>
                        <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                          {t("models.colActions")}
                        </th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-[var(--border-subtle)]">
                      {visibleRows.map((row, idx) => renderVariantRow(row, idx === 0))}
                    </tbody>
                  </table>
                </div>
              </Card>
            );
          })
        )}
      </div>
    </div>
  );
}
