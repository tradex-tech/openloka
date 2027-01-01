import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  ChevronUp,
  Download,
  FolderSearch,
  Loader2,
  Search,
  Star,
  Trash2,
  Upload,
  X,
  Zap,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import {
  LatestBuildBadge,
  RepoFreshnessMeta,
  VariantUpdateCaption,
} from "@/core/components/FreshnessBadge";
import { HelpIconTooltip, QuantBadge } from "@/core/components/QuantBadge";
import { SelectPopover } from "@/core/components/SelectPopover";
import { ratingBadgeClass } from "@/core/components/format";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  BackendKind,
  MirrorId,
  RemoteSortBy,
  StudioAcceleratorPack,
  StudioCatalogItem,
  StudioDownloadTask,
  StudioEngineStatus,
  StudioJobProgressEvent,
  StudioModelRecord,
  StudioRemoteModelResult,
} from "@/core/types/ipc";
import { useAppStore } from "@/features/settings/useAppStore";
import { findAcceleratorPackForFamily } from "@/features/studio/acceleratorMatch";
import { formatBytesCompact, isTauriRuntime } from "@/features/studio/studioUtils";
import { ActiveDownloadButton, findActiveStudioTask } from "./downloadMatch";
import { EngineStatusToolbar } from "./EngineStatusToolbar";
import { ImageRankingsBoard, VideoRankingsBoard } from "./ModelRankingsBoard";
import { basenameOf, formatDownloads } from "./groupResults";
import {
  getStudioModelCapability,
  StudioCapabilityBadge,
} from "./studioCapability";

interface StudioModelCatalogProps {
  mode: "local" | "discover";
  domain?: "image" | "video";
  activeStudioDownloads?: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadStarted?: () => void;
}

export function StudioModelCatalog({
  mode,
  domain = "image",
  activeStudioDownloads = [],
  onGoToDownloads,
  onDownloadStarted,
}: StudioModelCatalogProps) {
  const { t } = useTranslation();
  const defaultMirror = useAppStore((s) => s.defaultMirror);
  const [engine, setEngine] = useState<StudioEngineStatus | null>(null);
  const [installed, setInstalled] = useState<StudioModelRecord[]>([]);
  const [catalog, setCatalog] = useState<StudioCatalogItem[]>([]);
  const [acceleratorPacks, setAcceleratorPacks] = useState<StudioAcceleratorPack[]>([]);
  const [installingPackId, setInstallingPackId] = useState<string | null>(null);
  const [mirror, setMirror] = useState<MirrorId>(defaultMirror);
  const [recBackend, setRecBackend] = useState<BackendKind>("vulkan");
  const [busyJob, setBusyJob] = useState<StudioJobProgressEvent | null>(null);
  const [installingEngine, setInstallingEngine] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Remote search state
  const [query, setQuery] = useState("");
  const [lastQuery, setLastQuery] = useState("");
  const [sortBy, setSortBy] = useState<RemoteSortBy>("best_fit");
  const [onlyFitting, setOnlyFitting] = useState(false);
  const [searching, setSearching] = useState(false);
  const [hasSearched, setHasSearched] = useState(false);
  const [remoteResults, setRemoteResults] = useState<StudioRemoteModelResult[]>([]);
  const [expandedRepos, setExpandedRepos] = useState<Record<string, boolean>>({});

  const reload = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [eng, list, cat, hw, packs] = await Promise.all([
        tauriClient.studioGetEngineStatus(),
        tauriClient.studioListModels(),
        tauriClient.studioGetCatalog(),
        tauriClient.getHardwareSnapshot(),
        tauriClient.studioListAcceleratorPacks(),
      ]);
      setEngine(eng);
      setInstalled(list);
      setCatalog(cat);
      setRecBackend(hw.recommendedBackend);
      setAcceleratorPacks(packs);
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void reload();
    if (!isTauriRuntime()) return undefined;
    let disposed = false;
    const unsubs: Array<() => void> = [];
    void Promise.all([
      tauriClient.onStudioJobProgress((p) => {
        if (!disposed) setBusyJob(p);
      }),
      tauriClient.onStudioJobDone(() => {
        if (!disposed) {
          setBusyJob(null);
          setInstallingPackId(null);
          void reload();
        }
      }),
      tauriClient.onStudioJobError((e) => {
        if (!disposed) {
          setBusyJob(null);
          setInstallingPackId(null);
          setErrorMsg(e.error.message);
        }
      }),
      tauriClient.onStudioAssetsUpdated(() => {
        if (!disposed) void reload();
      }),
    ]).then((fns) => {
      for (const fn of fns) {
        if (disposed) fn();
        else unsubs.push(fn);
      }
    });
    return () => {
      disposed = true;
      for (const fn of unsubs) fn();
    };
  }, [reload]);

  const groupedRemote = useMemo(() => {
    const map = new Map<
      string,
      {
        repoId: string;
        author: string;
        repoName: string;
        downloads: number;
        repoUpdatedAtMs: number | null;
        items: StudioRemoteModelResult[];
        bestItem: StudioRemoteModelResult;
      }
    >();
    for (const item of remoteResults) {
      let g = map.get(item.repoId);
      if (!g) {
        const parts = item.repoId.split("/");
        g = {
          repoId: item.repoId,
          author: parts.length > 1 ? parts[0] : "",
          repoName: parts.length > 1 ? parts.slice(1).join("/") : item.repoId,
          downloads: Number(item.downloads),
          repoUpdatedAtMs: null,
          items: [],
          bestItem: item,
        };
        map.set(item.repoId, g);
      }
      g.items.push(item);
      const ts = item.repoUpdatedAtMs ?? item.updatedAtMs;
      if (ts != null && (g.repoUpdatedAtMs == null || ts > g.repoUpdatedAtMs)) {
        g.repoUpdatedAtMs = ts;
      }
      if (item.isBestForHardware) {
        g.bestItem = item;
      }
    }
    return Array.from(map.values()).sort((a, b) => {
      if (sortBy === "recent") {
        const diffTs = (b.repoUpdatedAtMs ?? 0) - (a.repoUpdatedAtMs ?? 0);
        if (diffTs !== 0) return diffTs;
        return b.downloads - a.downloads;
      }
      return b.downloads - a.downloads;
    });
  }, [remoteResults, sortBy]);

  const runSearch = async (opts?: {
    query?: string;
    mirror?: MirrorId;
    sortBy?: RemoteSortBy;
    onlyFitting?: boolean;
  }) => {
    const q = (opts?.query ?? query).trim();
    if (!q) return;
    const nextMirror = opts?.mirror ?? mirror;
    const nextSortBy = opts?.sortBy ?? sortBy;
    const nextFit = opts?.onlyFitting ?? onlyFitting;
    if (opts?.query !== undefined) setQuery(opts.query);
    setLastQuery(q);
    setSearching(true);
    setHasSearched(true);
    setExpandedRepos({});
    setErrorMsg(null);
    try {
      const list = await tauriClient.studioSearchRemoteModels({
        query: q,
        mirror: nextMirror,
        limit: 12,
        onlyFitting: nextFit,
        sortBy: nextSortBy,
      });
      setRemoteResults(list);
    } catch (err) {
      setErrorMsg(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_NETWORK"),
      );
      setRemoteResults([]);
    } finally {
      setSearching(false);
    }
  };

  const handleInstallEngine = async () => {
    setInstallingEngine(true);
    setErrorMsg(null);
    try {
      const st = await tauriClient.studioInstallSdcppEngine(recBackend);
      setEngine(st);
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    } finally {
      setInstallingEngine(false);
      setBusyJob(null);
    }
  };

  const handleImportZip = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
    });
    if (typeof selected !== "string" || !selected) return;
    setErrorMsg(null);
    try {
      const st = await tauriClient.studioImportSdcppZip(selected, recBackend);
      setEngine(st);
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleScanLocal = async () => {
    const selected = await open({ directory: true });
    if (typeof selected !== "string" || !selected) return;
    setErrorMsg(null);
    try {
      await tauriClient.studioScanLocalModels(selected);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleDownloadCatalog = async (item: StudioCatalogItem) => {
    setErrorMsg(null);
    try {
      await tauriClient.studioDownloadCatalogModel(item.id, mirror);
      onDownloadStarted?.();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleDownloadRemote = async (item: StudioRemoteModelResult) => {
    setErrorMsg(null);
    try {
      await tauriClient.studioDownloadRemoteModel({
        repoId: item.repoId,
        filename: item.filename,
        mirror: item.mirror,
      });
      onDownloadStarted?.();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleDelete = async (id: string) => {
    setErrorMsg(null);
    try {
      await tauriClient.studioDeleteModel(id);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const renderAutoPairBadge = (item: StudioRemoteModelResult) => {
    if (item.autoPairMode === "self_contained") {
      return (
        <InfoTooltip
          title={t("studio.models.autoPairHelp.selfContainedTitle")}
          body={t("studio.models.autoPairHelp.selfContainedBody")}
        >
          <Badge className="cursor-help border-dashed border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
            {t("studio.models.autoPairSelfContained")}
          </Badge>
        </InfoTooltip>
      );
    }
    if (item.autoPairMode === "auto_paired") {
      const missing = Number(item.missingCompanionBytes);
      if (missing === 0) {
        return (
          <InfoTooltip
            title={t("studio.models.autoPairHelp.readyTitle")}
            body={t("studio.models.autoPairHelp.readyBody")}
          >
            <Badge className="cursor-help border-dashed border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
              {t("studio.models.autoPairReady")}
            </Badge>
          </InfoTooltip>
        );
      }
      return (
        <InfoTooltip
          title={t("studio.models.autoPairHelp.missingTitle")}
          body={t("studio.models.autoPairHelp.missingBody")}
        >
          <Badge className="cursor-help border-dashed border-sky-500/25 bg-sky-500/10 text-[var(--accent-sky)]">
            {t("studio.models.autoPairMissing", { size: formatBytesCompact(missing) })}
          </Badge>
        </InfoTooltip>
      );
    }
    return (
      <InfoTooltip
        title={t("studio.models.autoPairHelp.manualTitle")}
        body={t("studio.models.autoPairHelp.manualBody")}
      >
        <Badge className="cursor-help border-dashed border-amber-500/25 bg-amber-500/10 text-[var(--accent-amber)]">
          {t("studio.models.autoPairManual")}
        </Badge>
      </InfoTooltip>
    );
  };

  const domainInstalled = useMemo(
    () =>
      installed.filter((m) =>
        domain === "video" ? m.role === "video" : m.role !== "video",
      ),
    [installed, domain],
  );
  const domainCatalog = useMemo(
    () =>
      catalog.filter((c) =>
        domain === "video" ? c.role === "video" : c.role !== "video",
      ),
    [catalog, domain],
  );

  return (
    <div className="space-y-4">
      {errorMsg && (
        <div className="flex items-center justify-between gap-2 rounded-xl border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-600 dark:text-red-400">
          <span className="truncate">{errorMsg}</span>
          <button type="button" onClick={() => setErrorMsg(null)} className="cursor-pointer">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {mode === "local" ? (
        <div className="space-y-4">
          <EngineStatusToolbar
            engineName="stable-diffusion.cpp"
            installed={Boolean(engine?.installed)}
            statusText={
              engine?.installed
                ? `${engine.version ?? "installed"} (${engine.backend ?? recBackend})`
                : t("studio.models.engineNotInstalled")
            }
            description={t("studio.models.engineDesc")}
            installProgress={
              installingEngine && busyJob
                ? {
                    label: t(`studio.job.phase.${busyJob.phase}`, {
                      defaultValue: busyJob.phase,
                    }),
                    percent: busyJob.percent,
                  }
                : null
            }
            actions={
              <>
                <Button variant="secondary" size="sm" onClick={() => void handleScanLocal()}>
                  <FolderSearch className="h-3.5 w-3.5" />
                  <span>{t("studio.models.scanLocal")}</span>
                </Button>
                <Button variant="secondary" size="sm" onClick={() => void handleImportZip()}>
                  <Upload className="h-3.5 w-3.5" />
                  <span>{t("studio.models.importZip")}</span>
                </Button>
                <Button
                  variant="primary"
                  size="sm"
                  disabled={installingEngine}
                  onClick={() => void handleInstallEngine()}
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>
                    {engine?.installed
                      ? t("studio.models.updateEngine")
                      : t("studio.models.installEngine")}
                  </span>
                </Button>
              </>
            }
          />

          {/* Installed Image & Edit Models — Single Flush Card */}
          <Card className="overflow-hidden p-0!">
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-3.5">
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {domain === "video"
                  ? t("studio.models.installedVideoTitle")
                  : t("studio.models.installedTitle")}
              </h2>
              <Badge>{domainInstalled.length}</Badge>
            </div>

            {domainInstalled.length === 0 ? (
              <p className="px-5 py-12 text-center text-xs text-[var(--text-muted)]">
                {domain === "video"
                  ? t("studio.models.installedVideoEmpty")
                  : t("studio.models.installedEmpty")}
              </p>
            ) : (
              <div className="divide-y divide-[var(--border-subtle)]">
                {domainInstalled.map((m) => {
                  const matchedPack = findAcceleratorPackForFamily(acceleratorPacks, m.family);
                  const isEnablingAccel =
                    matchedPack !== undefined && installingPackId === matchedPack.id;
                  return (
                  <div
                    key={m.id}
                    className="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 text-xs transition hover:bg-[var(--bg-muted)]/45"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-500" />
                        <span className="truncate text-[13px] font-semibold leading-snug text-[var(--text-primary)]">
                          {m.displayName}
                        </span>
                        <StudioCapabilityBadge
                          capability={getStudioModelCapability(m.family, m.role)}
                        />
                        {m.quantLabel && <QuantBadge label={m.quantLabel} />}
                        {matchedPack?.installed && (
                          <span title={t("models.autoAcceleratedHint")} className="shrink-0">
                            <Badge className="border-emerald-500/25 bg-emerald-500/10 text-[10px] text-emerald-700 dark:text-emerald-300">
                              <Zap className="mr-1 h-3 w-3" />
                              {t("models.autoAccelerated")}
                            </Badge>
                          </span>
                        )}
                        <span className="tabular-nums text-[var(--text-muted)]">
                          {formatBytesCompact(Number(m.totalSizeBytes))}
                        </span>
                      </div>
                      <div
                        title={m.primaryPath}
                        className="mt-1.5 truncate pl-4 font-mono text-[11px] leading-normal text-[var(--text-muted)]"
                      >
                        {m.primaryPath}
                      </div>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      {matchedPack && !matchedPack.installed && (
                        <Button
                          variant="secondary"
                          size="sm"
                          disabled={installingPackId !== null}
                          onClick={() => {
                            setInstallingPackId(matchedPack.id);
                            setErrorMsg(null);
                            void tauriClient
                              .studioInstallAcceleratorPack(matchedPack.id, mirror)
                              .then(() => reload())
                              .catch((err) => {
                                setInstallingPackId(null);
                                setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
                              });
                          }}
                        >
                          {isEnablingAccel ? (
                            <Loader2 className="h-3.5 w-3.5 animate-spin" />
                          ) : (
                            <Zap className="h-3.5 w-3.5 text-[var(--accent)]" />
                          )}
                          <span>
                            {isEnablingAccel
                              ? t("models.enablingAcceleration")
                              : t("models.enableAcceleration")}
                          </span>
                        </Button>
                      )}
                      <Button variant="ghost" size="sm" onClick={() => void handleDelete(m.id)}>
                        <Trash2 className="h-3.5 w-3.5 text-red-500" />
                        <span>{t("common.remove")}</span>
                      </Button>
                    </div>
                  </div>
                  );
                })}
              </div>
            )}
          </Card>
        </div>
      ) : (
        <div className="space-y-4">
          {/* Online Search Bar */}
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
                placeholder={
                  domain === "video"
                    ? t("studio.models.searchVideoPlaceholder")
                    : t("studio.models.searchPlaceholder")
                }
                className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2 text-sm outline-none focus:border-[var(--accent)]"
              />
              <Button variant="primary" disabled={searching} onClick={() => void runSearch()}>
                <Search className="h-4 w-4" />
                {searching ? t("models.searching") : t("models.searchBtn")}
              </Button>
            </div>

            {hasSearched && (
              <div className="flex flex-wrap items-center justify-between gap-3 pt-0.5 text-xs text-[var(--text-secondary)]">
                <label className="inline-flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={onlyFitting}
                    onChange={(e) => {
                      const checked = e.target.checked;
                      setOnlyFitting(checked);
                      if (lastQuery) void runSearch({ query: lastQuery, onlyFitting: checked });
                    }}
                    className="accent-[var(--accent)]"
                  />
                  <span>{t("models.onlyFitting")}</span>
                </label>
                <div className="flex flex-wrap items-center gap-3">
                  <span className="text-[11px] text-[var(--text-muted)]">
                    {t("studio.models.searchHint")}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setHasSearched(false);
                      setQuery("");
                      setLastQuery("");
                      setRemoteResults([]);
                    }}
                    className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3 w-3" />
                    {t("rankings.backToBoard")}
                  </button>
                </div>
              </div>
            )}
          </Card>

          {!hasSearched &&
            (domain === "video" ? (
              <VideoRankingsBoard
                mirror={mirror}
                catalog={domainCatalog}
                activeStudioDownloads={activeStudioDownloads}
                onGoToDownloads={onGoToDownloads}
                onDownloadCatalog={(item) => void handleDownloadCatalog(item)}
              />
            ) : (
              <ImageRankingsBoard
                mirror={mirror}
                catalog={domainCatalog}
                activeStudioDownloads={activeStudioDownloads}
                onGoToDownloads={onGoToDownloads}
                onDownloadCatalog={(item) => void handleDownloadCatalog(item)}
              />
            ))}

          {/* Author-Grouped Collapsible Search Results matching LLM RemoteSearch UX */}
          {hasSearched && (
            <div className="space-y-3">
              {groupedRemote.length === 0 ? (
                <Card>
                  <p className="py-8 text-center text-sm text-[var(--text-muted)]">
                    {searching ? t("models.searching") : t("studio.models.noSearchResults")}
                  </p>
                </Card>
              ) : (
                groupedRemote.map((group) => {
                  const expanded = Boolean(expandedRepos[group.repoId]);
                  const visibleRows = expanded ? group.items : [group.bestItem];
                  const hasMore = group.items.length > 1;
                  return (
                    <Card key={group.repoId} className="overflow-hidden p-0!">
                      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
                        <div className="flex min-w-0 flex-wrap items-center gap-2">
                          {group.author && (
                            <Badge className="font-mono text-[11px]">{group.author}</Badge>
                          )}
                          <h3 className="truncate text-sm font-semibold text-[var(--text-primary)]">
                            {group.repoName}
                          </h3>
                          <StudioCapabilityBadge
                            capability={getStudioModelCapability(
                              group.bestItem.family,
                              group.bestItem.role,
                            )}
                          />
                          <RepoFreshnessMeta updatedAtMs={group.repoUpdatedAtMs} />
                          <span className="whitespace-nowrap text-xs tabular-nums text-[var(--text-muted)]">
                            {t("models.downloadsCount", {
                              count: formatDownloads(group.downloads),
                            })}
                          </span>
                          <Badge>{t("models.variantCount", { count: group.items.length })}</Badge>
                        </div>

                        {hasMore && (
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() =>
                              setExpandedRepos((prev) => ({
                                ...prev,
                                [group.repoId]: !prev[group.repoId],
                              }))
                            }
                          >
                            {expanded ? (
                              <ChevronUp className="h-3.5 w-3.5" />
                            ) : (
                              <ChevronDown className="h-3.5 w-3.5" />
                            )}
                            {expanded
                              ? t("models.hideVariants")
                              : t("models.showAllVariants", { count: group.items.length })}
                          </Button>
                        )}
                      </div>

                      <div className="overflow-x-auto">
                        <table className="w-full min-w-[820px] table-fixed border-collapse text-xs">
                          <colgroup>
                            <col />
                            <col className="w-[100px]" />
                            <col className="w-[132px]" />
                            <col className="w-[160px]" />
                            <col className="w-[124px]" />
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
                                {t("models.colRating")}
                              </th>
                              <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                                {t("models.colActions")}
                              </th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-[var(--border-subtle)]">
                            {visibleRows.map((item) => (
                              <tr
                                key={`${item.repoId}/${item.filename}`}
                                className={`transition hover:bg-[var(--bg-muted)]/45 ${
                                  item.isBestForHardware ? "bg-[var(--accent-soft)]/50" : ""
                                }`}
                              >
                                <td className="px-5 py-3 text-left">
                                  <div className="flex min-w-0 flex-wrap items-center gap-2">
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
                                    {renderAutoPairBadge(item)}
                                  </div>
                                  <VariantUpdateCaption
                                    updatedAtMs={item.updatedAtMs}
                                    updateSummary={item.updateSummary}
                                  />
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-3 text-left font-mono tabular-nums text-[var(--text-secondary)]">
                                  {formatBytesCompact(Number(item.sizeBytes))}
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-3 text-left">
                                  {item.quantLabel ? (
                                    <QuantBadge label={item.quantLabel} />
                                  ) : (
                                    <span className="text-[var(--text-muted)]">—</span>
                                  )}
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-3 text-left">
                                  <div className="inline-flex items-center gap-2">
                                    <Badge className={ratingBadgeClass(item.fit.rating)}>
                                      {t(`planner.ratings.${item.fit.rating}`)}
                                    </Badge>
                                    {item.fit.estimatedSeconds !== null && (
                                      <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                                        ~{item.fit.estimatedSeconds}s
                                      </span>
                                    )}
                                  </div>
                                </td>
                                <td className="whitespace-nowrap px-5 py-3 text-right">
                                  {(() => {
                                    const active = findActiveStudioTask(
                                      activeStudioDownloads,
                                      null,
                                      item.repoId,
                                      item.filename,
                                    );
                                    if (active && onGoToDownloads) {
                                      return (
                                        <ActiveDownloadButton
                                          state={{
                                            status: active.status,
                                            downloadedBytes: Number(active.downloadedBytes),
                                            totalBytes: Number(active.totalBytes),
                                          }}
                                          onClick={onGoToDownloads}
                                        />
                                      );
                                    }
                                    return (
                                      <Button
                                        variant="primary"
                                        size="sm"
                                        onClick={() => void handleDownloadRemote(item)}
                                      >
                                        <Download className="h-3.5 w-3.5" />
                                        <span>{t("common.download")}</span>
                                      </Button>
                                    );
                                  })()}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    </Card>
                  );
                })
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
