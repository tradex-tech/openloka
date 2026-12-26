import type { NavId } from "@/app/navRegistry";
import type { StudioAsset, StudioModelRecord, StudioSession } from "@/core/types/ipc";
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

/**
 * Dev-only visual preview fixture activated strictly when:
 * `import.meta.env.DEV && !isTauriRuntime() && ?preview=1`
 * Vite completely strips this module from production exe builds.
 */
export function applyDevPreviewIfRequested(
  setActiveNav: (nav: NavId) => void,
  setModelsDomain: (domain: "llm" | "image") => void,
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
    setModelsDomain(params.get("domain") === "llm" ? "llm" : "image");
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
  const tool: StudioActiveTool =
    state === "annotate" ? "annotate" : state === "outpaint" ? "outpaint" : "none";

  useStudioStore.setState({
    installedModels: [sampleModel],
    selectedModelFamily: sampleModel.family,
    sessions: [sampleSession],
    activeSessionId: isEmpty ? null : sampleSession.id,
    sessionAssets: isEmpty ? [] : [sampleAsset],
    activeAsset: isEmpty ? null : sampleAsset,
    lineage: isEmpty ? [] : [sampleAsset],
    allAssetsCount: 1,
    inboxCount: 1,
    favoritesCount: 0,
    assets: [sampleAsset],
    activeTool: isEmpty ? "none" : tool,
    promptMode: isEmpty ? "generate" : "edit",
    steps: 8,
    cfgScale: 1.0,
    sampler: "euler",
    denoiseStrength: 0.7,
    width: 1024,
    height: 768,
    lastError: null,
    noticeKey: null,
  });
}
