import type {
  ExperienceRating,
  MirrorId,
  RemoteModelResult,
  RemoteSortBy,
  StudioRemoteModelResult,
} from "@/core/types/ipc";

export interface RepoModelGroup {
  repoId: string;
  author: string;
  repoName: string;
  downloads: number;
  mirror: MirrorId;
  bestItem: RemoteModelResult;
  variants: RemoteModelResult[];
  topFitScore: number;
  hasBestMatch: boolean;
  repoUpdatedAtMs: number | null;
}

/** Splits `author/repo` cleanly into `[author, repoName]`. */
function splitRepoId(repoId: string): [string, string] {
  const idx = repoId.indexOf("/");
  if (idx === -1) return ["", repoId];
  return [repoId.slice(0, idx), repoId.slice(idx + 1)];
}

/** Returns the file basename for display even when a GGUF lives in a nested folder. */
export function basenameOf(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** Formats download counts concisely (`1.2M`, `14.5k`, `850`). */
export function formatDownloads(count: number): string {
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}k`;
  return String(count);
}

/**
 * Groups flattened `RemoteModelResult` items by `repoId` (author/model), promoting
 * the best-matching quantization as `bestItem` while keeping all sibling versions
 * accessible under `variants`.
 */
export function groupRemoteResultsByRepo(
  results: RemoteModelResult[],
  sortBy: RemoteSortBy = "best_fit",
): RepoModelGroup[] {
  const map = new Map<string, RemoteModelResult[]>();
  for (const item of results) {
    const existing = map.get(item.repoId);
    if (existing) {
      existing.push(item);
    } else {
      map.set(item.repoId, [item]);
    }
  }

  const groups: RepoModelGroup[] = [];
  for (const [repoId, items] of map.entries()) {
    const sorted = [...items].sort((a, b) => {
      if (a.isBestForHardware !== b.isBestForHardware) {
        return a.isBestForHardware ? -1 : 1;
      }
      if (a.fit.fitScore !== b.fit.fitScore) {
        return b.fit.fitScore - a.fit.fitScore;
      }
      if (a.isLatestUpdate !== b.isLatestUpdate) {
        return a.isLatestUpdate ? -1 : 1;
      }
      const aTs = a.updatedAtMs ?? 0;
      const bTs = b.updatedAtMs ?? 0;
      if (aTs !== bTs) {
        return bTs - aTs;
      }
      return a.sizeBytes - b.sizeBytes;
    });

    let repoUpdatedAtMs: number | null = null;
    for (const v of sorted) {
      const candidate = v.repoUpdatedAtMs ?? v.updatedAtMs;
      if (candidate != null && (repoUpdatedAtMs == null || candidate > repoUpdatedAtMs)) {
        repoUpdatedAtMs = candidate;
      }
    }

    const bestItem = sorted[0];
    const [author, repoName] = splitRepoId(repoId);
    groups.push({
      repoId,
      author,
      repoName,
      downloads: bestItem.downloads,
      mirror: bestItem.mirror,
      bestItem,
      variants: sorted,
      topFitScore: bestItem.fit.fitScore,
      hasBestMatch: sorted.some((v) => v.isBestForHardware),
      repoUpdatedAtMs,
    });
  }

  groups.sort((a, b) => {
    if (sortBy === "recent") {
      const diffTs = (b.repoUpdatedAtMs ?? 0) - (a.repoUpdatedAtMs ?? 0);
      if (diffTs !== 0) return diffTs;
      if (a.hasBestMatch !== b.hasBestMatch) return a.hasBestMatch ? -1 : 1;
      if (a.topFitScore !== b.topFitScore) return b.topFitScore - a.topFitScore;
      return b.downloads - a.downloads;
    }
    if (sortBy === "downloads") {
      if (a.downloads !== b.downloads) return b.downloads - a.downloads;
      if (a.hasBestMatch !== b.hasBestMatch) return a.hasBestMatch ? -1 : 1;
      return b.topFitScore - a.topFitScore;
    }
    if (a.hasBestMatch !== b.hasBestMatch) {
      return a.hasBestMatch ? -1 : 1;
    }
    if (a.topFitScore !== b.topFitScore) {
      return b.topFitScore - a.topFitScore;
    }
    if (a.downloads !== b.downloads) {
      return b.downloads - a.downloads;
    }
    return (b.repoUpdatedAtMs ?? 0) - (a.repoUpdatedAtMs ?? 0);
  });

  return groups;
}

export interface StudioRepoModelGroup {
  repoId: string;
  author: string;
  repoName: string;
  downloads: number;
  repoUpdatedAtMs: number | null;
  items: StudioRemoteModelResult[];
  bestItem: StudioRemoteModelResult;
  topRatingRank: number;
  hasBestMatch: boolean;
}

function experienceRatingRank(rating: ExperienceRating): number {
  switch (rating) {
    case "fast":
      return 4;
    case "smooth":
      return 3;
    case "usable_slow":
      return 2;
    case "nvme_stretch":
      return 1;
    case "not_recommended":
    default:
      return 0;
  }
}

/**
 * Groups flattened `StudioRemoteModelResult` items by `repoId` with symmetric
 * variant & repository sorting (`best_fit` | `recent` | `downloads`) matching LLM search.
 */
export function groupStudioRemoteResultsByRepo(
  results: StudioRemoteModelResult[],
  sortBy: RemoteSortBy = "best_fit",
): StudioRepoModelGroup[] {
  const map = new Map<string, StudioRemoteModelResult[]>();
  for (const item of results) {
    const existing = map.get(item.repoId);
    if (existing) {
      existing.push(item);
    } else {
      map.set(item.repoId, [item]);
    }
  }

  const groups: StudioRepoModelGroup[] = [];
  for (const [repoId, rawItems] of map.entries()) {
    const sorted = [...rawItems].sort((a, b) => {
      if (a.isBestForHardware !== b.isBestForHardware) {
        return a.isBestForHardware ? -1 : 1;
      }
      const rDiff = experienceRatingRank(b.fit.rating) - experienceRatingRank(a.fit.rating);
      if (rDiff !== 0) return rDiff;
      if (a.isLatestUpdate !== b.isLatestUpdate) {
        return a.isLatestUpdate ? -1 : 1;
      }
      const tsDiff = (b.updatedAtMs ?? 0) - (a.updatedAtMs ?? 0);
      if (tsDiff !== 0) return tsDiff;
      return Number(a.sizeBytes) - Number(b.sizeBytes);
    });

    let repoUpdatedAtMs: number | null = null;
    for (const v of sorted) {
      const candidate = v.repoUpdatedAtMs ?? v.updatedAtMs;
      if (candidate != null && (repoUpdatedAtMs == null || candidate > repoUpdatedAtMs)) {
        repoUpdatedAtMs = candidate;
      }
    }

    const bestItem = sorted[0];
    const [author, repoName] = splitRepoId(repoId);
    groups.push({
      repoId,
      author,
      repoName,
      downloads: Number(bestItem.downloads),
      repoUpdatedAtMs,
      items: sorted,
      bestItem,
      topRatingRank: experienceRatingRank(bestItem.fit.rating),
      hasBestMatch: sorted.some((v) => v.isBestForHardware),
    });
  }

  groups.sort((a, b) => {
    if (sortBy === "recent") {
      const diffTs = (b.repoUpdatedAtMs ?? 0) - (a.repoUpdatedAtMs ?? 0);
      if (diffTs !== 0) return diffTs;
      if (a.topRatingRank !== b.topRatingRank) return b.topRatingRank - a.topRatingRank;
      return b.downloads - a.downloads;
    }
    if (sortBy === "downloads") {
      if (a.downloads !== b.downloads) return b.downloads - a.downloads;
      return b.topRatingRank - a.topRatingRank;
    }
    if (a.topRatingRank !== b.topRatingRank) {
      return b.topRatingRank - a.topRatingRank;
    }
    if (a.hasBestMatch !== b.hasBestMatch) {
      return a.hasBestMatch ? -1 : 1;
    }
    if (a.downloads !== b.downloads) {
      return b.downloads - a.downloads;
    }
    return (b.repoUpdatedAtMs ?? 0) - (a.repoUpdatedAtMs ?? 0);
  });

  return groups;
}
