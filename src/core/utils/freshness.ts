export const DAY_MS = 24 * 60 * 60 * 1000;
export const RECENT_REPO_WINDOW_MS = 14 * DAY_MS;

export type RelativeUpdateDescriptor =
  | { kind: "today"; isoDate: string }
  | { kind: "days"; days: number; isoDate: string }
  | { kind: "date"; isoDate: string };

function pad2(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

/** Formats a UTC millisecond timestamp into deterministic `YYYY-MM-DD`. */
export function formatIsoDate(timestampMs: number | null | undefined): string | null {
  if (timestampMs == null || !Number.isFinite(timestampMs) || timestampMs <= 0) {
    return null;
  }
  const d = new Date(timestampMs);
  if (Number.isNaN(d.getTime())) return null;
  return `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())}`;
}

/** Returns true when `timestampMs` is within the last 14 days relative to `nowMs`. */
export function isRecentlyUpdated(
  timestampMs: number | null | undefined,
  nowMs: number = Date.now(),
): boolean {
  if (timestampMs == null || !Number.isFinite(timestampMs) || timestampMs <= 0) {
    return false;
  }
  const ageMs = nowMs - timestampMs;
  return ageMs <= RECENT_REPO_WINDOW_MS && ageMs >= -DAY_MS;
}

/** Resolves a structured relative-update descriptor for localized rendering. */
export function describeRelativeUpdate(
  timestampMs: number | null | undefined,
  nowMs: number = Date.now(),
): RelativeUpdateDescriptor | null {
  const isoDate = formatIsoDate(timestampMs);
  if (!isoDate || timestampMs == null) return null;
  const diffMs = Math.max(0, nowMs - timestampMs);
  const days = Math.floor(diffMs / DAY_MS);
  if (days === 0) return { kind: "today", isoDate };
  if (days < 14) return { kind: "days", days, isoDate };
  return { kind: "date", isoDate };
}
