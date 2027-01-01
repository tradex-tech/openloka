import { describe, expect, it } from "vitest";
import {
  DAY_MS,
  describeRelativeUpdate,
  formatIsoDate,
  isRecentlyUpdated,
} from "./freshness";

describe("freshness utilities", () => {
  const anchorNow = Date.UTC(2027, 0, 1, 12, 0, 0); // 2027-01-01T12:00:00Z

  it("formats UTC millisecond timestamps into YYYY-MM-DD", () => {
    expect(formatIsoDate(Date.UTC(2026, 11, 28, 14, 18, 33))).toBe("2026-12-28");
    expect(formatIsoDate(null)).toBeNull();
    expect(formatIsoDate(0)).toBeNull();
  });

  it("detects recently updated repositories within a 14-day window", () => {
    expect(isRecentlyUpdated(anchorNow - 3 * DAY_MS, anchorNow)).toBe(true);
    expect(isRecentlyUpdated(anchorNow - 14 * DAY_MS, anchorNow)).toBe(true);
    expect(isRecentlyUpdated(anchorNow - 15 * DAY_MS, anchorNow)).toBe(false);
    expect(isRecentlyUpdated(null, anchorNow)).toBe(false);
  });

  it("describes today, N-days-ago, and older calendar dates cleanly", () => {
    expect(describeRelativeUpdate(anchorNow - 2 * 3600 * 1000, anchorNow)).toEqual({
      kind: "today",
      isoDate: "2027-01-01",
    });
    expect(describeRelativeUpdate(anchorNow - 4 * DAY_MS, anchorNow)).toEqual({
      kind: "days",
      days: 4,
      isoDate: "2026-12-28",
    });
    expect(describeRelativeUpdate(Date.UTC(2026, 11, 7, 14, 4, 57), anchorNow)).toEqual({
      kind: "date",
      isoDate: "2026-12-07",
    });
  });
});
