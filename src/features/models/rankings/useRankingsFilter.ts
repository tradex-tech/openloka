import { useCallback, useEffect, useMemo, useState } from "react";
import { tauriClient } from "@/core/ipc/tauriClient";
import type {
  ExperienceRating,
  MirrorId,
  RankedImageItem,
  RankedLlmItem,
  RankedVideoItem,
  RankingsSnapshot,
  StudioCatalogItem,
  StudioModelCapability,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { getStudioModelCapability } from "../studioCapability";

export type LlmSortKey = "overall" | "coding" | "reasoning" | "lightweight";
export type ImageSortKey = "overall" | "t2i" | "edit" | "hybrid";
export type VideoSortKey = "overall" | "t2v" | "i2v";
export type HardwareScope = "fast_smooth" | "include_slow" | "all";

export function ratingMatchesScope(
  rating: ExperienceRating | undefined,
  scope: HardwareScope,
): boolean {
  if (scope === "all") return true;
  if (!rating) return false;
  if (scope === "fast_smooth") return rating === "fast" || rating === "smooth";
  return (
    rating === "fast" ||
    rating === "smooth" ||
    rating === "usable_slow" ||
    rating === "nvme_stretch"
  );
}

export function ratingTooltipKeys(rating: ExperienceRating, reasonCode?: string | null) {
  const isStretch = rating === "usable_slow" && reasonCode === "HINT_STRETCH_RAM_OR_MMAP";
  const titleKey =
    rating === "fast"
      ? "models.ratingHelp.fastTitle"
      : rating === "smooth"
        ? "models.ratingHelp.smoothTitle"
        : rating === "usable_slow"
          ? "models.ratingHelp.usableSlowTitle"
          : rating === "nvme_stretch"
            ? "models.ratingHelp.nvmeStretchTitle"
            : "models.ratingHelp.notRecommendedTitle";
  const bodyKey =
    rating === "fast"
      ? "models.ratingHelp.fastBody"
      : rating === "smooth"
        ? "models.ratingHelp.smoothBody"
        : rating === "usable_slow"
          ? isStretch
            ? "models.ratingHelp.usableSlowStretchBody"
            : "models.ratingHelp.usableSlowBody"
          : rating === "nvme_stretch"
            ? "models.ratingHelp.nvmeStretchBody"
            : "models.ratingHelp.notRecommendedBody";
  return { titleKey, bodyKey };
}

export function useRankings(mirror: MirrorId) {
  const [snapshot, setSnapshot] = useState<RankingsSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const load = useCallback(
    async (forceRefresh = false) => {
      if (!isTauriRuntime()) {
        if (
          import.meta.env.DEV &&
          typeof window !== "undefined" &&
          window.location.search.includes("preview=1")
        ) {
          const { buildDevPreviewRankingsSnapshot } = await import(
            "@/core/dev/previewRankingsFixture"
          );
          setSnapshot(buildDevPreviewRankingsSnapshot());
        }
        return;
      }
      if (forceRefresh) setRefreshing(true);
      else setLoading(true);
      try {
        const res = await tauriClient.getModelRankings({ mirror, forceRefresh });
        setSnapshot(res);
      } catch {
        // Ignore outside Tauri or transient offline error; bundled fallback runs server-side.
      } finally {
        setLoading(false);
        setRefreshing(false);
      }
    },
    [mirror],
  );

  useEffect(() => {
    void load(false);
  }, [load]);

  return { snapshot, loading, refreshing, refresh: () => void load(true) };
}

export function useFilteredLlmRankings(
  snapshot: RankingsSnapshot | null,
  sortBy: LlmSortKey,
  scope: HardwareScope,
  showClosed: boolean,
): RankedLlmItem[] {
  return useMemo<RankedLlmItem[]>(() => {
    if (!snapshot) return [];
    const filtered = snapshot.llm.filter((item) => {
      if (!item.isOpenWeight) return showClosed;
      return ratingMatchesScope(item.bestVariant?.fit.rating, scope);
    });
    return [...filtered].sort((a, b) => {
      if (sortBy === "coding") return (b.codingScore ?? -1) - (a.codingScore ?? -1);
      if (sortBy === "reasoning") return (b.reasoningScore ?? -1) - (a.reasoningScore ?? -1);
      if (sortBy === "lightweight") {
        const aFast = a.bestVariant?.fit.rating === "fast" ? 1 : 0;
        const bFast = b.bestVariant?.fit.rating === "fast" ? 1 : 0;
        if (aFast !== bFast) return bFast - aFast;
        const aSize = a.bestVariant?.sizeBytes ?? Number.MAX_SAFE_INTEGER;
        const bSize = b.bestVariant?.sizeBytes ?? Number.MAX_SAFE_INTEGER;
        const aCompact = aSize <= 6_500_000_000 ? 1 : 0;
        const bCompact = bSize <= 6_500_000_000 ? 1 : 0;
        if (aCompact !== bCompact) return bCompact - aCompact;
        return b.overallScore - a.overallScore;
      }
      return b.overallScore - a.overallScore;
    });
  }, [snapshot, sortBy, scope, showClosed]);
}

function capabilityMatchesImageTab(
  cap: StudioModelCapability,
  sortBy: ImageSortKey,
): boolean {
  if (sortBy === "overall") return true;
  if (sortBy === "hybrid") return cap === "hybrid";
  if (sortBy === "t2i") return cap === "t2i" || cap === "hybrid";
  return cap === "edit" || cap === "hybrid";
}

export function useFilteredImageRankings(
  snapshot: RankingsSnapshot | null,
  catalog: StudioCatalogItem[],
  sortBy: ImageSortKey,
  scope: HardwareScope,
  showClosed: boolean,
) {
  const catalogById = useMemo(() => {
    const map = new Map<string, StudioCatalogItem>();
    for (const c of catalog) map.set(c.id, c);
    return map;
  }, [catalog]);

  const visibleClassic = useMemo(() => {
    const rankedIds = new Set<string>();
    for (const item of snapshot?.image ?? []) {
      if (item.catalogId) rankedIds.add(item.catalogId);
    }
    return catalog.filter((c) => {
      if (rankedIds.has(c.id) || !ratingMatchesScope(c.fit.rating, scope)) return false;
      const cap = getStudioModelCapability(c.family, c.role);
      return capabilityMatchesImageTab(cap, sortBy);
    });
  }, [catalog, snapshot, scope, sortBy]);

  const visibleItems = useMemo<RankedImageItem[]>(() => {
    if (!snapshot) return [];
    const filtered = snapshot.image.filter((item) => {
      if (!item.isOpenWeight) return showClosed;
      if (!ratingMatchesScope(item.fit?.rating, scope)) return false;
      if (sortBy !== "overall") {
        const cat = item.catalogId ? catalogById.get(item.catalogId) : undefined;
        const cap = getStudioModelCapability(
          cat?.family ?? item.catalogId ?? item.name,
          cat?.role,
        );
        if (!capabilityMatchesImageTab(cap, sortBy)) return false;
      }
      return true;
    });
    return [...filtered].sort((a, b) => {
      if (sortBy === "t2i") return (b.t2iScore ?? -1) - (a.t2iScore ?? -1);
      if (sortBy === "edit") return (b.editScore ?? -1) - (a.editScore ?? -1);
      return b.overallScore - a.overallScore;
    });
  }, [snapshot, sortBy, scope, showClosed, catalogById]);

  return { catalogById, visibleItems, visibleClassic };
}

export function useFilteredVideoRankings(
  snapshot: RankingsSnapshot | null,
  catalog: StudioCatalogItem[],
  sortBy: VideoSortKey,
  scope: HardwareScope,
  showClosed: boolean,
) {
  const catalogById = useMemo(() => {
    const map = new Map<string, StudioCatalogItem>();
    for (const c of catalog) map.set(c.id, c);
    return map;
  }, [catalog]);

  const visibleUnrankedCatalog = useMemo(() => {
    const rankedIds = new Set<string>();
    for (const item of snapshot?.video ?? []) {
      if (item.catalogId) rankedIds.add(item.catalogId);
    }
    return catalog.filter((c) => !rankedIds.has(c.id) && ratingMatchesScope(c.fit.rating, scope));
  }, [catalog, snapshot, scope]);

  const visibleItems = useMemo<RankedVideoItem[]>(() => {
    if (!snapshot) return [];
    const filtered = (snapshot.video ?? []).filter((item) => {
      if (!item.isOpenWeight) return showClosed;
      return ratingMatchesScope(item.fit?.rating, scope);
    });
    return [...filtered].sort((a, b) => {
      if (sortBy === "t2v") return (b.t2vScore ?? -1) - (a.t2vScore ?? -1);
      if (sortBy === "i2v") return (b.i2vScore ?? -1) - (a.i2vScore ?? -1);
      return b.overallScore - a.overallScore;
    });
  }, [snapshot, sortBy, scope, showClosed]);

  return { catalogById, visibleItems, visibleUnrankedCatalog };
}
