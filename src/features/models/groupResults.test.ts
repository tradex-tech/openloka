import { describe, expect, it } from "vitest";
import type { RemoteModelResult, StudioRemoteModelResult } from "@/core/types/ipc";
import {
  basenameOf,
  formatDownloads,
  groupRemoteResultsByRepo,
  groupStudioRemoteResultsByRepo,
} from "./groupResults";

function makeItem(overrides: Partial<RemoteModelResult>): RemoteModelResult {
  return {
    repoId: "unsloth/Qwen3-8B-GGUF",
    filename: "Qwen3-8B-Q4_K_M.gguf",
    sizeBytes: 5_000_000_000,
    shardCount: 1,
    quantLabel: "Q4_K_M",
    quantQualityTier: "balanced_recommended",
    downloads: 12000,
    mirror: "huggingface",
    isBestForHardware: false,
    expectedSha256: null,
    security: null,
    traits: [],
    repoUpdatedAtMs: null,
    updatedAtMs: null,
    updateSummary: null,
    isLatestUpdate: false,
    fit: {
      rating: "fast",
      fitScore: 95,
      quantTier: "balanced_recommended",
      isBestForHardware: false,
      isLikelyMoe: false,
      reasonCode: null,
      bestReasonCode: null,
    },
    ...overrides,
  };
}

describe("groupRemoteResultsByRepo", () => {
  it("groups variants by repo, pins bestItem, and sorts repos cleanly", () => {
    const items: RemoteModelResult[] = [
      makeItem({
        repoId: "bartowski/Qwen3-8B-GGUF",
        filename: "Qwen3-8B-Q5_K_M.gguf",
        sizeBytes: 6_000_000_000,
        downloads: 5000,
        isBestForHardware: false,
        fit: {
          rating: "fast",
          fitScore: 92,
          quantTier: "balanced_recommended",
          isBestForHardware: false,
          isLikelyMoe: false,
          reasonCode: null,
          bestReasonCode: null,
        },
      }),
      makeItem({
        repoId: "unsloth/Qwen3-8B-GGUF",
        filename: "Q8_0/Qwen3-8B-Q8_0.gguf",
        sizeBytes: 8_700_000_000,
        downloads: 25000,
        isBestForHardware: false,
        fit: {
          rating: "fast",
          fitScore: 93,
          quantTier: "lossless",
          isBestForHardware: false,
          isLikelyMoe: false,
          reasonCode: null,
          bestReasonCode: null,
        },
      }),
      makeItem({
        repoId: "unsloth/Qwen3-8B-GGUF",
        filename: "Qwen3-8B-UD-Q4_K_XL.gguf",
        sizeBytes: 5_200_000_000,
        downloads: 25000,
        isBestForHardware: true,
        fit: {
          rating: "fast",
          fitScore: 100,
          quantTier: "dynamic_imatrix",
          isBestForHardware: true,
          isLikelyMoe: false,
          reasonCode: null,
          bestReasonCode: null,
        },
      }),
    ];

    const groups = groupRemoteResultsByRepo(items);
    expect(groups).toHaveLength(2);
    expect(groups[0].repoId).toBe("unsloth/Qwen3-8B-GGUF");
    expect(groups[0].author).toBe("unsloth");
    expect(groups[0].repoName).toBe("Qwen3-8B-GGUF");
    expect(groups[0].bestItem.filename).toBe("Qwen3-8B-UD-Q4_K_XL.gguf");
    expect(groups[0].variants).toHaveLength(2);
    expect(groups[0].variants[1].filename).toBe("Q8_0/Qwen3-8B-Q8_0.gguf");
    expect(groups[1].repoId).toBe("bartowski/Qwen3-8B-GGUF");

    expect(basenameOf("Q8_0/Qwen3-8B-Q8_0.gguf")).toBe("Qwen3-8B-Q8_0.gguf");
    expect(formatDownloads(1_250_000)).toBe("1.3M");
    expect(formatDownloads(25_400)).toBe("25.4k");
    expect(formatDownloads(420)).toBe("420");
  });

  it("sorts repos by recent update timestamp and orders newer variant builds first on fit ties", () => {
    const dec07 = Date.UTC(2026, 11, 7, 14, 4, 57);
    const dec28 = Date.UTC(2026, 11, 28, 14, 19, 19);
    const dec31 = Date.UTC(2026, 11, 31, 2, 27, 39);

    const items: RemoteModelResult[] = [
      makeItem({
        repoId: "unsloth/Qwen4-35B-A3B-GGUF",
        filename: "UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M.gguf",
        sizeBytes: 21_000_000_000,
        downloads: 50_000,
        repoUpdatedAtMs: dec28,
        updatedAtMs: dec07,
        updateSummary: "Official Qwen4 MTP update",
        isLatestUpdate: false,
      }),
      makeItem({
        repoId: "unsloth/Qwen4-35B-A3B-GGUF",
        filename: "UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL.gguf",
        sizeBytes: 22_000_000_000,
        downloads: 50_000,
        repoUpdatedAtMs: dec28,
        updatedAtMs: dec28,
        updateSummary: "Unsloth Dynamic v3.5",
        isLatestUpdate: true,
      }),
      makeItem({
        repoId: "SC117/Qwen4-35B-A3B-abliterated-UD-GGUF",
        filename: "Qwen4-35B-A3B-abliterated-UD-Q4_K_XL.gguf",
        sizeBytes: 22_000_000_000,
        downloads: 400,
        repoUpdatedAtMs: dec31,
        updatedAtMs: dec31,
      }),
    ];

    const byRecent = groupRemoteResultsByRepo(items, "recent");
    expect(byRecent[0].repoId).toBe("SC117/Qwen4-35B-A3B-abliterated-UD-GGUF");
    expect(byRecent[1].repoId).toBe("unsloth/Qwen4-35B-A3B-GGUF");
    expect(byRecent[1].variants[0].filename).toContain("UD-Q4_K_XL");
    expect(byRecent[1].variants[0].isLatestUpdate).toBe(true);
  });

  it("sorts Studio repo groups distinctly for best_fit, recent, and downloads", () => {
    const baseStudio: StudioRemoteModelResult = {
      repoId: "org/slow-popular",
      filename: "model-fp16.safetensors",
      sizeBytes: BigInt(16_000_000_000),
      quantLabel: "FP16",
      downloads: BigInt(90_000),
      mirror: "huggingface",
      family: "flux1-schnell",
      role: "t2i",
      fit: {
        rating: "usable_slow",
        estimatedSeconds: 45,
        warningCode: null,
        recommendedQuant: null,
      },
      isBestForHardware: true,
      autoPairMode: "self_contained",
      missingCompanionBytes: BigInt(0),
      companionCount: 0,
      repoUpdatedAtMs: Date.UTC(2026, 10, 1),
      updatedAtMs: Date.UTC(2026, 10, 1),
      updateSummary: null,
      isLatestUpdate: false,
    };

    const fastFresh: StudioRemoteModelResult = {
      ...baseStudio,
      repoId: "org/fast-fresh",
      filename: "model-Q4_K_S.gguf",
      sizeBytes: BigInt(6_500_000_000),
      quantLabel: "Q4_K_S",
      downloads: BigInt(1_500),
      fit: {
        ...baseStudio.fit,
        rating: "fast",
        estimatedSeconds: 8,
      },
      repoUpdatedAtMs: Date.UTC(2026, 11, 30),
      updatedAtMs: Date.UTC(2026, 11, 30),
    };

    const list = [baseStudio, fastFresh];
    expect(groupStudioRemoteResultsByRepo(list, "best_fit")[0].repoId).toBe("org/fast-fresh");
    expect(groupStudioRemoteResultsByRepo(list, "downloads")[0].repoId).toBe("org/slow-popular");
    expect(groupStudioRemoteResultsByRepo(list, "recent")[0].repoId).toBe("org/fast-fresh");
  });
});
