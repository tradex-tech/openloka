import type { RankingsSnapshot, RemoteModelResult } from "@/core/types/ipc";

function makePreviewVariant(
  repoId: string,
  filename: string,
  sizeBytes: number,
  quantLabel: string,
  rating: "fast" | "smooth",
  isLikelyMoe: boolean,
): RemoteModelResult {
  return {
    repoId,
    filename,
    sizeBytes,
    shardCount: 1,
    quantLabel,
    quantQualityTier: "balanced_recommended",
    downloads: 125_000,
    mirror: "huggingface",
    fit: {
      rating,
      fitScore: 95,
      quantTier: "balanced_recommended",
      isBestForHardware: true,
      isLikelyMoe,
      reasonCode: null,
      bestReasonCode: "BEST_LINEAR_VULKAN",
    },
    isBestForHardware: true,
    expectedSha256: null,
    security: null,
    traits: [],
  };
}

export function buildDevPreviewRankingsSnapshot(): RankingsSnapshot {
  const gemmaVar = makePreviewVariant(
    "unsloth/gemma-4-26B-A4B-it-GGUF",
    "gemma-4-26B-A4B-it-UD-IQ4_XS.gguf",
    13_926_000_000,
    "UD-IQ4_XS",
    "fast",
    true,
  );
  const qwenVar = makePreviewVariant(
    "Qwen/Qwen3-14B-GGUF",
    "Qwen3-14B-Q4_K_M.gguf",
    8_988_000_000,
    "Q4_K_M",
    "fast",
    false,
  );
  return {
    updatedAt: "2026-12-28",
    sourceMode: "preview",
    sources: [
      { id: "arena", name: "Chatbot Arena", url: "https://lmarena.ai" },
      { id: "artificial", name: "Artificial Analysis", url: "https://artificialanalysis.ai" },
    ],
    llm: [
      {
        id: "gemma-4-26b-a4b",
        name: "Gemma 4 26B A4B Instruct",
        provider: "Google",
        paramsLabel: "26B (A4B MoE)",
        isOpenWeight: true,
        isMoe: true,
        isNew: true,
        overallScore: 1348,
        codingScore: 1336,
        reasoningScore: 1352,
        sourceNote: "Arena Elo",
        bestVariant: gemmaVar,
        variants: [gemmaVar],
        installedModelId: "m-gemma-26b",
      },
      {
        id: "qwen3-14b",
        name: "Qwen3 14B Instruct",
        provider: "Alibaba",
        paramsLabel: "14B Dense",
        isOpenWeight: true,
        isMoe: false,
        isNew: false,
        overallScore: 1322,
        codingScore: 1330,
        reasoningScore: 1318,
        sourceNote: "Arena Elo",
        bestVariant: qwenVar,
        variants: [qwenVar],
        installedModelId: null,
      },
    ],
    image: [
      {
        id: "qwen-image-2.1",
        name: "Qwen-Image 2.1",
        provider: "Alibaba",
        isOpenWeight: true,
        isNew: true,
        overallScore: 1188,
        t2iScore: 1192,
        editScore: 1184,
        sourceNote: "Image Arena",
        catalogId: "qwen-image-2.1-q4k",
        repoId: "unsloth/Qwen-Image-2.1-GGUF",
        filename: "qwen-image-2.1-Q4_K_M.gguf",
        sizeBytes: 10_400_000_000,
        role: "t2i",
        fit: {
          rating: "fast",
          estimatedSeconds: 12,
          warningCode: null,
          recommendedQuant: "Q4_K_M",
        },
        installed: true,
      },
    ],
    video: [],
  };
}
