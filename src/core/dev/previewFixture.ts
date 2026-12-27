import type { NavId } from "@/app/navRegistry";
import type { StudioAsset, StudioModelRecord, StudioSession } from "@/core/types/ipc";
import { useChatStore } from "@/features/chat/useChatStore";
import { useMcpStore } from "@/features/mcp/useMcpStore";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { useAppStore } from "@/features/settings/useAppStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { useStudioStore, type StudioActiveTool } from "@/features/studio/useStudioStore";

const SAMPLE_ARTWORK_SVG = encodeURIComponent(`
<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="768" viewBox="0 0 1024 768">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#1e293b"/>
      <stop offset="55%" stop-color="#334155"/>
      <stop offset="100%" stop-color="#b45309"/>
    </linearGradient>
    <radialGradient id="sun" cx="50%" cy="62%" r="28%">
      <stop offset="0%" stop-color="#fde68a" stop-opacity="0.95"/>
      <stop offset="100%" stop-color="#f59e0b" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1024" height="768" fill="url(#sky)"/>
  <circle cx="512" cy="480" r="240" fill="url(#sun)"/>
  <circle cx="512" cy="475" r="78" fill="#fef3c7" opacity="0.92"/>
  <path d="M0 540 L180 410 L350 510 L560 360 L790 500 L1024 390 L1024 768 L0 768 Z" fill="#0f172a" opacity="0.88"/>
  <path d="M0 600 L240 490 L480 570 L720 465 L1024 585 L1024 768 L0 768 Z" fill="#020617" opacity="0.96"/>
  <rect x="36" y="34" width="220" height="36" rx="18" fill="#0f172a" fill-opacity="0.65" stroke="#475569" stroke-opacity="0.6"/>
  <text x="56" y="57" fill="#e2e8f0" font-family="sans-serif" font-size="14" font-weight="600">Preview Artwork · 1024x768</text>
</svg>
`);

const SAMPLE_DATA_URL = `data:image/svg+xml;charset=utf-8,${SAMPLE_ARTWORK_SVG}`;

function buildPortraitSvg(width: number, height: number, isUpscaled: boolean): string {
  const accent = isUpscaled ? "#38bdf8" : "#f59e0b";
  const ring = isUpscaled ? "#e0f2fe" : "#fef3c7";
  const label = isUpscaled ? "4x Upscaled 2304x4096" : "Original 576x1024";
  const svg = `
<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 576 1024">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="${isUpscaled ? "#0f172a" : "#1f2937"}"/>
      <stop offset="100%" stop-color="${isUpscaled ? "#1e293b" : "#374151"}"/>
    </linearGradient>
  </defs>
  <rect width="576" height="1024" fill="url(#bg)"/>
  <circle cx="288" cy="400" r="150" fill="none" stroke="${accent}" stroke-width="10"/>
  <circle cx="288" cy="400" r="96" fill="${ring}" opacity="0.9"/>
  <circle cx="248" cy="382" r="14" fill="#0f172a"/>
  <circle cx="328" cy="382" r="14" fill="#0f172a"/>
  <path d="M242 438 Q288 474 334 438" fill="none" stroke="#0f172a" stroke-width="10" stroke-linecap="round"/>
  <rect x="96" y="610" width="384" height="220" rx="28" fill="${accent}" opacity="0.22" stroke="${accent}" stroke-width="6"/>
  <line x1="0" y1="512" x2="576" y2="512" stroke="${ring}" stroke-width="3" stroke-dasharray="14 10" opacity="0.5"/>
  <line x1="120" y1="0" x2="120" y2="1024" stroke="${ring}" stroke-width="2" opacity="0.3"/>
  <line x1="456" y1="0" x2="456" y2="1024" stroke="${ring}" stroke-width="2" opacity="0.3"/>
  <text x="288" y="920" text-anchor="middle" fill="#f8fafc" font-family="sans-serif" font-size="28" font-weight="600">${label}</text>
</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/**
 * Dev-only visual preview fixture activated strictly when:
 * `import.meta.env.DEV && !isTauriRuntime() && ?preview=1`
 * Vite completely strips this module from production exe builds.
 */
export function applyDevPreviewIfRequested(
  setActiveNav: (nav: NavId) => void,
  setModelsDomain: (domain: "llm" | "image" | "video") => void,
): void {
  if (!import.meta.env.DEV || isTauriRuntime() || typeof window === "undefined") {
    return;
  }
  const params = new URLSearchParams(window.location.search);
  if (params.get("preview") !== "1") {
    return;
  }

  const tab = params.get("tab") ?? "studio";
  const state = params.get("state") ?? "img2img";
  const theme = params.get("theme");

  if (theme === "dark" || theme === "light" || theme === "system") {
    useAppStore.getState().setTheme(theme);
  }

  if (tab === "models") {
    const dom = params.get("domain");
    setModelsDomain(dom === "llm" ? "llm" : dom === "video" ? "video" : "image");
    setActiveNav("models");
  } else if (tab === "chat" || tab === "hardware" || tab === "gateway" || tab === "settings" || tab === "studio") {
    setActiveNav(tab);
  }

  const now = BigInt(Date.now());
  const sampleModel: StudioModelRecord = {
    id: "preview-z-image-turbo",
    displayName: "Z-Image-Turbo (GGUF Q4_K_M)",
    family: "z-image-turbo",
    role: "t2i",
    engineKind: "sd.cpp",
    sourceType: "downloaded",
    primaryPath: "C:\\preview\\z_image_turbo-Q4_K_M.gguf",
    componentsJson: "{}",
    totalSizeBytes: BigInt(7_814_117_380),
    quantLabel: "Q4_K_M",
    createdAtMs: now,
  };

  const sampleSession: StudioSession = {
    id: "preview-session-1",
    title: "Sunset Mountain Study",
    assetCount: BigInt(1),
    coverPath: SAMPLE_DATA_URL,
    latestPrompt: "minimal sunset mountain landscape, warm amber glow",
    createdAtMs: now,
    updatedAtMs: now,
  };

  const sampleAsset: StudioAsset = {
    id: "preview-asset-1",
    collectionId: null,
    sessionId: sampleSession.id,
    mediaType: "image",
    rootAssetId: "preview-asset-1",
    parentAssetId: null,
    versionIndex: BigInt(1),
    operation: "t2i",
    filePath: SAMPLE_DATA_URL,
    thumbPath: SAMPLE_DATA_URL,
    mimeType: "image/svg+xml",
    width: 1024,
    height: 768,
    durationMs: null,
    fileSizeBytes: BigInt(230_700),
    modelId: sampleModel.id,
    prompt: "minimal sunset mountain landscape, warm amber glow",
    enhancedPrompt: null,
    negativePrompt: null,
    paramsJson: JSON.stringify({ steps: 8, cfg: 1.0, seed: 42 }),
    elapsedMs: BigInt(14_200),
    isFavorite: false,
    tags: [],
    createdAtMs: now,
  };

  const isEmpty = state === "empty";
  const isCompare = state === "compare";
  const isIdPhoto = state === "id_photo";
  const isVideo = tab === "studio" && state === "video";
  const isVlmMcp = tab === "chat" && state === "vlm_mcp";

  if (isVideo) {
    const videoModel: StudioModelRecord = {
      id: "preview-wan22-5b",
      displayName: "Wan 2.2 TI2V 5B (GGUF Q4_K_M)",
      family: "wan2.2-ti2v-5b",
      role: "video",
      engineKind: "sd.cpp",
      sourceType: "downloaded",
      primaryPath: "C:\\preview\\Wan2.2-TI2V-5B-Q4_K_M.gguf",
      componentsJson: "{}",
      totalSizeBytes: BigInt(8_497_662_272),
      quantLabel: "Q4_K_M",
      createdAtMs: now,
    };
    const videoAsset: StudioAsset = {
      ...sampleAsset,
      id: "preview-video-1",
      mediaType: "video",
      operation: "video",
      filePath: "",
      thumbPath: SAMPLE_DATA_URL,
      mimeType: "video/webm",
      width: 832,
      height: 480,
      durationMs: BigInt(2062),
      fileSizeBytes: BigInt(1_840_000),
      modelId: videoModel.id,
      prompt: "slow drone pan over glowing misty mountains at sunrise",
    };
    const videoSession: StudioSession = {
      ...sampleSession,
      id: "preview-session-vid",
      title: "Sunrise Mountains Video",
      assetCount: BigInt(1),
      coverPath: SAMPLE_DATA_URL,
    };
    useStudioStore.setState({
      installedModels: [videoModel, sampleModel],
      selectedModelFamily: videoModel.family,
      sessions: [videoSession],
      activeSessionId: videoSession.id,
      sessionAssets: [videoAsset],
      activeAsset: videoAsset,
      lineage: [videoAsset],
      allAssetsCount: 1,
      inboxCount: 1,
      favoritesCount: 0,
      assets: [videoAsset],
      activeTool: "none",
      promptMode: "generate",
      lastError: null,
      noticeKey: null,
    });
    return;
  }

  if (tab === "settings" || isVlmMcp) {
    useMcpStore.setState({
      servers: [
        {
          id: "preview-mcp-calc",
          name: "Local Math & Files",
          command: "node",
          args: ["scripts/mcp-math.mjs"],
          env: {},
          enabled: true,
          autoApprove: false,
        },
      ],
      statuses: [
        {
          id: "preview-mcp-calc",
          name: "Local Math & Files",
          connected: true,
          enabled: true,
          toolCount: 2,
          lastError: null,
        },
      ],
      tools: [
        {
          serverId: "preview-mcp-calc",
          serverName: "Local Math & Files",
          name: "sum_numbers",
          qualifiedName: "mcp__preview-mcp-calc__sum_numbers",
          description: "Adds two numbers accurately via local Node.js MCP server.",
          inputSchemaJson: JSON.stringify({
            type: "object",
            properties: { a: { type: "number" }, b: { type: "number" } },
            required: ["a", "b"],
          }),
        },
      ],
      pendingApprovals: isVlmMcp
        ? [
            {
              approvalId: "preview-approval-1",
              requestId: "preview-req-1",
              serverId: "preview-mcp-calc",
              serverName: "Local Math & Files",
              toolName: "sum_numbers",
              argumentsJson: JSON.stringify({ a: 17, b: 25 }),
            },
          ]
        : [],
    });
  }

  if (isVlmMcp) {
    useRuntimeStore.setState({
      status: {
        state: "running",
        activeModelId: "preview-qwen3vl",
        activeModelName: "Qwen3VL-8B-Instruct (Q4_K_M)",
        activeEngineId: "llama-vulkan-b13638",
        activeProfile: null,
        plan: null,
        lastError: null,
        idleSecondsRemaining: null,
        supportsVision: true,
      },
    });
    useChatStore.setState({
      conversations: [
        {
          id: "preview-conv-vlm",
          projectId: null,
          title: "VLM + MCP Preview",
          modelId: "preview-qwen3vl",
          systemPrompt: null,
          createdAt: Date.now(),
          updatedAt: Date.now(),
        },
      ],
      activeConversationId: "preview-conv-vlm",
      messages: [
        {
          id: "preview-msg-u1",
          conversationId: "preview-conv-vlm",
          role: "user",
          content: "Describe this image and compute 17 + 25 using the local MCP tool.",
          thinkingContent: null,
          modelId: "preview-qwen3vl",
          metrics: null,
          attachments: [
            {
              dataUrl: SAMPLE_DATA_URL,
              mimeType: "image/svg+xml",
              name: "sunset-study.svg",
            },
          ],
          createdAt: Date.now() - 5000,
        },
        {
          id: "preview-msg-a1",
          conversationId: "preview-conv-vlm",
          role: "assistant",
          content: "I see a minimalist sunset mountain landscape with a warm amber glow. Requesting `sum_numbers` to calculate 17 + 25.",
          thinkingContent: null,
          modelId: "preview-qwen3vl",
          metrics: {
            ttftMs: 420,
            durationMs: 1650,
            promptTokens: 312,
            completionTokens: 28,
            promptTokensPerSec: 742.5,
            tokensPerSec: 22.4,
            peakVramMb: 6120,
            peakRamMb: 12480,
          },
          attachments: [],
          createdAt: Date.now() - 2000,
        },
      ],
      streamingRequestId: "preview-req-1",
      streamingContent: "",
      streamingThinking: "",
      streamingToolEvents: [
        {
          serverName: "Local Math & Files",
          toolName: "sum_numbers",
          argumentsJson: "{\"a\":17,\"b\":25}",
          resultText: "42",
          isError: false,
          approved: true,
        },
      ],
    });
  }
  const toolParam = params.get("tool");
  const tool: StudioActiveTool =
    toolParam === "ocr" || toolParam === "upscale" || toolParam === "retouch" || toolParam === "annotate"
      ? toolParam
      : state === "annotate"
        ? "annotate"
        : state === "outpaint"
          ? "outpaint"
          : isIdPhoto
            ? "cutout"
            : "none";

  if (isCompare) {
    const beforeUrl = buildPortraitSvg(576, 1024, false);
    const afterUrl = buildPortraitSvg(2304, 4096, true);
    const beforeAsset: StudioAsset = {
      ...sampleAsset,
      id: "preview-compare-before",
      versionIndex: BigInt(1),
      operation: "t2i",
      filePath: beforeUrl,
      thumbPath: beforeUrl,
      width: 576,
      height: 1024,
      fileSizeBytes: BigInt(620_000),
      prompt: "portrait alignment test",
    };
    const afterAsset: StudioAsset = {
      ...sampleAsset,
      id: "preview-compare-after",
      parentAssetId: beforeAsset.id,
      versionIndex: BigInt(2),
      operation: "upscale",
      filePath: afterUrl,
      thumbPath: afterUrl,
      width: 2304,
      height: 4096,
      fileSizeBytes: BigInt(9_930_000),
      prompt: "portrait alignment test",
    };
    const compareSession: StudioSession = {
      ...sampleSession,
      title: "Portrait 4x Upscale Compare",
      assetCount: BigInt(2),
      coverPath: afterUrl,
    };
    useStudioStore.setState({
      installedModels: [sampleModel],
      selectedModelFamily: sampleModel.family,
      sessions: [compareSession],
      activeSessionId: compareSession.id,
      sessionAssets: [beforeAsset, afterAsset],
      activeAsset: afterAsset,
      compareBeforeAsset: beforeAsset,
      compareEnabled: true,
      pendingEditDecision: false,
      lineage: [beforeAsset, afterAsset],
      allAssetsCount: 2,
      inboxCount: 2,
      favoritesCount: 0,
      assets: [afterAsset, beforeAsset],
      activeTool: "none",
      promptMode: "generate",
      aspectRatio: "9:16",
      qualityPreset: "fast",
      width: 576,
      height: 1024,
      steps: 6,
      cfgScale: 1.0,
      sampler: "euler",
      lastError: null,
      noticeKey: null,
    });
    return;
  }

  const activeSampleAsset: StudioAsset = isIdPhoto
    ? {
        ...sampleAsset,
        id: "preview-id-photo-src",
        filePath: buildPortraitSvg(576, 1024, false),
        thumbPath: buildPortraitSvg(576, 1024, false),
        width: 576,
        height: 1024,
        prompt: "studio portrait headshot",
      }
    : sampleAsset;

  useStudioStore.setState({
    installedModels: [sampleModel],
    selectedModelFamily: sampleModel.family,
    sessions: [sampleSession],
    activeSessionId: isEmpty ? null : sampleSession.id,
    sessionAssets: isEmpty ? [] : [activeSampleAsset],
    activeAsset: isEmpty ? null : activeSampleAsset,
    lineage: isEmpty ? [] : [activeSampleAsset],
    allAssetsCount: 1,
    inboxCount: 1,
    favoritesCount: 0,
    assets: [activeSampleAsset],
    activeTool: isEmpty ? "none" : tool,
    promptMode: isEmpty ? "generate" : "edit",
    steps: 8,
    cfgScale: 1.0,
    sampler: "euler",
    denoiseStrength: 0.7,
    width: isIdPhoto ? 576 : 1024,
    height: isIdPhoto ? 1024 : 768,
    ocrResult:
      tool === "ocr"
        ? {
            blocks: [
              { text: "OpenLoom Local Studio", confidence: 0.99, bbox: [120, 110, 420, 56] },
              { text: "100% 離線隱私文字擷取", confidence: 0.97, bbox: [120, 210, 380, 48] },
            ],
            fullText: "OpenLoom Local Studio\n100% 離線隱私文字擷取",
            elapsedMs: 312,
            imageWidth: 1024,
            imageHeight: 768,
          }
        : null,
    ocrAssetId: tool === "ocr" ? activeSampleAsset.id : null,
    ocrLoading: false,
    ocrHighlightIndex: tool === "ocr" ? 0 : null,
    lastError: null,
    noticeKey: null,
  });
}
