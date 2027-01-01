import type { NavId } from "@/app/navRegistry";
import type { StudioAsset, StudioModelRecord, StudioSession } from "@/core/types/ipc";
import { useArenaStore } from "@/features/arena/useArenaStore";
import { useChatStore } from "@/features/chat/useChatStore";
import { useMcpStore } from "@/features/mcp/useMcpStore";
import { useLlmAcceleratorsStore } from "@/features/models/LlmAcceleratorPacksPanel";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { useAppStore } from "@/features/settings/useAppStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { useStudioStore, type StudioActiveTool } from "@/features/studio/useStudioStore";
import { applyChatRagPreview } from "./previewRagFixture";
import { applyChatWorkbenchPreview } from "./previewWorkbenchFixture";
import { applyCommercialPreview } from "./previewCommercialFixture";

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

  if (applyCommercialPreview(tab, state, setActiveNav)) {
    return;
  }

  if (tab === "models") {
    const dom = params.get("domain");
    setModelsDomain(dom === "llm" ? "llm" : dom === "video" ? "video" : "image");
    setActiveNav("models");
    useLlmAcceleratorsStore.setState({
      models: [
        {
          id: "preview-qwen3-14b",
          displayName: "Qwen3-14B-Instruct (Q4_K_M)",
          path: "C:\\models\\Qwen3-14B-Q4_K_M.gguf",
          sourceType: "downloaded",
          directoryId: null,
          architecture: "qwen3",
          quantLabel: "Q4_K_M",
          quantQualityTier: "balanced_recommended",
          fileSizeBytes: 8_988_000_000,
          shardCount: 1,
          isMoe: false,
          blockCount: 48,
          expertCount: null,
          maxContextLen: 32768,
          metadata: null,
          lastUsedAt: null,
          createdAt: Date.now(),
          trustTier: "verified",
          sha256Verified: true,
          templateAuditStatus: "clean",
          forceSafeTemplate: false,
          traits: [],
        },
        {
          id: "preview-gemma3-12b",
          displayName: "Gemma-3-12B-It (Q4_K_M)",
          path: "C:\\models\\gemma-3-12b-it-Q4_K_M.gguf",
          sourceType: "downloaded",
          directoryId: null,
          architecture: "gemma3",
          quantLabel: "Q4_K_M",
          quantQualityTier: "balanced_recommended",
          fileSizeBytes: 7_840_000_000,
          shardCount: 1,
          isMoe: false,
          blockCount: 48,
          expertCount: null,
          maxContextLen: 32768,
          metadata: null,
          lastUsedAt: null,
          createdAt: Date.now(),
          trustTier: "verified",
          sha256Verified: true,
          templateAuditStatus: "clean",
          forceSafeTemplate: false,
          traits: [],
        },
      ],
      packs: [
        {
          id: "qwen3-0.6b-drafter-q4km",
          displayName: "Qwen3 0.6B Speculative Drafter (Q4_K_M)",
          targetFamily: "Qwen3 Dense",
          targetArch: "qwen3",
          targetMinParamsLabel: "14B / 32B Dense",
          publisher: "unsloth",
          trustTier: "verified",
          repoId: "unsloth/Qwen3-0.6B-GGUF",
          remotePath: "Qwen3-0.6B-Q4_K_M.gguf",
          localFilename: "qwen3-0.6b-drafter-q4_k_m.gguf",
          sizeBytes: 396_705_472,
          expectedSha256: "ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a",
          method: "draft_simple",
          recommendedDraftNMax: 6,
          speedupHint: "~1.3x–1.7x Code/JSON",
          installed: true,
        },
        {
          id: "qwen2.5-coder-0.5b-drafter-q4km",
          displayName: "Qwen2.5-Coder 0.5B Official Drafter (Q4_K_M)",
          targetFamily: "Qwen2.5 / Coder Dense",
          targetArch: "qwen2",
          targetMinParamsLabel: "14B / 32B / 72B Dense",
          publisher: "Qwen",
          trustTier: "verified",
          repoId: "Qwen/Qwen2.5-Coder-0.5B-Instruct-GGUF",
          remotePath: "qwen2.5-coder-0.5b-instruct-q4_k_m.gguf",
          localFilename: "qwen2.5-coder-0.5b-drafter-q4_k_m.gguf",
          sizeBytes: 491_400_064,
          expectedSha256: "1d9614638d18024d0fbb36575a15f1302a3adf044df10345688ec4f6e1c4ff32",
          method: "draft_simple",
          recommendedDraftNMax: 6,
          speedupHint: "~1.4x–2.0x Coding",
          installed: false,
        },
        {
          id: "gemma3-1b-drafter-q4km",
          displayName: "Gemma 3 1B Speculative Drafter (Q4_K_M)",
          targetFamily: "Gemma 3 Dense",
          targetArch: "gemma3",
          targetMinParamsLabel: "12B / 27B Dense",
          publisher: "unsloth",
          trustTier: "verified",
          repoId: "unsloth/gemma-3-1b-it-GGUF",
          remotePath: "gemma-3-1b-it-Q4_K_M.gguf",
          localFilename: "gemma-3-1b-drafter-q4_k_m.gguf",
          sizeBytes: 806_058_272,
          expectedSha256: "8270790f3ab69fdfe860b7b64008d9a19986d8df7e407bb018184caa08798ebd",
          method: "draft_simple",
          recommendedDraftNMax: 6,
          speedupHint: "~1.3x–1.7x Dense",
          installed: true,
        },
      ],
      verdicts: [
        {
          targetModelId: "preview-qwen3-14b",
          targetModelName: "Qwen3-14B-Instruct",
          packId: "qwen3-0.6b-drafter-q4km",
          draftFilename: "qwen3-0.6b-drafter-q4_k_m.gguf",
          hardwareFp: "preview-arc140t",
          baselineDecodeTps: 10.2,
          speculativeDecodeTps: 14.9,
          speedupRatio: 1.46,
          baselineTtftMs: 280,
          speculativeTtftMs: 390,
          ttftDeltaMs: 110,
          passed: true,
          measuredAtMs: Date.now(),
        },
        {
          targetModelId: "preview-gemma3-12b",
          targetModelName: "Gemma-3-12B-It",
          packId: "gemma3-1b-drafter-q4km",
          draftFilename: "gemma-3-1b-drafter-q4_k_m.gguf",
          hardwareFp: "preview-arc140t",
          baselineDecodeTps: 11.4,
          speculativeDecodeTps: 11.8,
          speedupRatio: 1.04,
          baselineTtftMs: 290,
          speculativeTtftMs: 410,
          ttftDeltaMs: 120,
          passed: false,
          measuredAtMs: Date.now(),
        },
      ],
    });
  } else if (
    tab === "chat" ||
    tab === "hardware" ||
    tab === "benchmark" ||
    tab === "gateway" ||
    tab === "settings" ||
    tab === "studio"
  ) {
    setActiveNav(tab);
  }

  if (tab === "benchmark") {
    const hw = {
      schemaVersion: "1.0",
      openlokaVersion: "0.5.1",
      osFamily: "Windows",
      arch: "x86_64",
      cpuModel: "Intel(R) Core(TM) Ultra 9 285H",
      cpuPhysicalCores: 16,
      cpuPCores: 6,
      ramTotalGb: 31,
      gpuVendor: "Intel",
      gpuName: "Intel(R) Arc(TM) 140T GPU",
      gpuIsIntegrated: true,
      gpuVramGb: 18.0,
      hardwareClass: "unified_memory_igpu" as const,
    };
    const sampleRun = {
      id: "preview-arena-run-1",
      createdAt: Date.now(),
      prompt:
        "Write a clean Rust function that merges overlapping integer intervals, explain its time and space complexity in two bullet points, and include one concise unit test.",
      systemPrompt: null,
      maxTokens: 512,
      temperature: 0.2,
      thinkingBudget: "off" as const,
      winnerModelId: "m-gemma-26b",
      hardwareSummary: hw,
      entries: [
        {
          id: "e-qwen4b",
          runId: "preview-arena-run-1",
          modelId: "m-qwen-4b",
          modelName: "Qwen3-4B-Instruct",
          quant: "Q4_K_M",
          fileSizeBytes: 2_500_000_000,
          backend: "vulkan" as const,
          engineVersion: "b13733",
          status: "done" as const,
          loadTimeMs: 2850,
          ttftMs: 210,
          promptTokens: 42,
          completionTokens: 164,
          promptTokensPerSec: 182.4,
          decodeTokensPerSec: 22.8,
          durationMs: 7420,
          peakVramMb: 3420,
          peakRamMb: 10820,
          thinkingText: null,
          outputText:
            "```rust\npub fn merge_intervals(mut iv: Vec<[i32; 2]>) -> Vec<[i32; 2]> {\n    iv.sort_unstable_by_key(|x| x[0]);\n    let mut out: Vec<[i32; 2]> = Vec::new();\n    for [s, e] in iv {\n        if let Some(last) = out.last_mut().filter(|l| s <= l[1]) {\n            last[1] = last[1].max(e);\n        } else {\n            out.push([s, e]);\n        }\n    }\n    out\n}\n```\n- Time: O(n log n) due to sorting.\n- Space: O(n) for the merged output vector.",
          errorMessage: null,
        },
        {
          id: "e-qwen8b",
          runId: "preview-arena-run-1",
          modelId: "m-qwen-8b",
          modelName: "Qwen3VL-8B-Instruct",
          quant: "Q4_K_M",
          fileSizeBytes: 5_030_000_000,
          backend: "vulkan" as const,
          engineVersion: "b13733",
          status: "done" as const,
          loadTimeMs: 6120,
          ttftMs: 390,
          promptTokens: 42,
          completionTokens: 188,
          promptTokensPerSec: 94.5,
          decodeTokensPerSec: 12.6,
          durationMs: 15280,
          peakVramMb: 6840,
          peakRamMb: 14210,
          thinkingText: null,
          outputText:
            "Here is an iterative interval merger in idiomatic Rust:\n- Sort ranges by start index (`O(n log n)`).\n- Merge adjacent or overlapping bounds in one linear pass (`O(n)` extra space).",
          errorMessage: null,
        },
        {
          id: "e-gemma26b",
          runId: "preview-arena-run-1",
          modelId: "m-gemma-26b",
          modelName: "Gemma-4-26B-A4B-It",
          quant: "UD-IQ4_XS",
          fileSizeBytes: 13_600_000_000,
          backend: "vulkan" as const,
          engineVersion: "b13733",
          status: "done" as const,
          loadTimeMs: 13720,
          ttftMs: 740,
          promptTokens: 42,
          completionTokens: 212,
          promptTokensPerSec: 38.2,
          decodeTokensPerSec: 8.6,
          durationMs: 25410,
          peakVramMb: 10960,
          peakRamMb: 19450,
          thinkingText: "Sort intervals by start coordinate, then fold overlapping pairs into the output vector.",
          outputText:
            "```rust\npub fn merge(mut ranges: Vec<(i32, i32)>) -> Vec<(i32, i32)> {\n    if ranges.is_empty() { return ranges; }\n    ranges.sort_unstable_by_key(|r| r.0);\n    let mut merged = vec![ranges[0]];\n    for &(s, e) in &ranges[1..] {\n        let last = merged.last_mut().unwrap();\n        if s <= last.1 { last.1 = last.1.max(e); } else { merged.push((s, e)); }\n    }\n    merged\n}\n```\n- Time complexity: `O(n log n)` dominated by sorting.\n- Space complexity: `O(n)` in the worst case with disjoint ranges.",
          errorMessage: null,
        },
      ],
    };
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="400" viewBox="0 0 960 400"><rect width="960" height="400" rx="18" fill="#0b101b" stroke="#1f2937" stroke-width="2"/><text x="36" y="46" fill="#f8fafc" font-family="Inter,Segoe UI,sans-serif" font-size="22" font-weight="700">OpenLoka Hardware Scorecard</text><text x="924" y="44" text-anchor="end" fill="#94a3b8" font-family="Inter,Segoe UI,sans-serif" font-size="13">v0.5.1 · 2026-12-29</text><rect x="36" y="66" width="888" height="58" rx="12" fill="#0f172a" stroke="#1e293b"/><text x="54" y="90" fill="#e2e8f0" font-family="Inter,Segoe UI,sans-serif" font-size="13" font-weight="600">Intel(R) Arc(TM) 140T GPU (18.0 GB UMA)</text><text x="54" y="111" fill="#94a3b8" font-family="Inter,Segoe UI,sans-serif" font-size="12">Intel Core Ultra 9 285H · 31 GB RAM · Windows</text><text x="36" y="148" fill="#64748b" font-family="Inter,Segoe UI,sans-serif" font-size="11" font-weight="600">MODEL / QUANT</text><text x="330" y="148" fill="#64748b" font-family="Inter,Segoe UI,sans-serif" font-size="11" font-weight="600">DECODE SPEED (tok/s)</text><text x="908" y="148" text-anchor="end" fill="#64748b" font-family="Inter,Segoe UI,sans-serif" font-size="11" font-weight="600">TTFT · PREFILL · VRAM</text><rect x="36" y="158" width="888" height="52" rx="10" fill="#111827" stroke="#10b98166"/><text x="52" y="180" fill="#f1f5f9" font-family="Inter,Segoe UI,sans-serif" font-size="13" font-weight="600">Qwen3-4B-Instruct</text><text x="52" y="198" fill="#94a3b8" font-family="monospace" font-size="11">Q4_K_M · 2.3 GB · vulkan</text><rect x="330" y="179" width="200" height="10" rx="5" fill="#1e293b"/><rect x="330" y="179" width="200" height="10" rx="5" fill="#10b981"/><text x="544" y="188" fill="#34d399" font-family="monospace" font-size="12" font-weight="700">22.8 t/s</text><text x="908" y="188" text-anchor="end" fill="#94a3b8" font-family="monospace" font-size="11">210 ms · 182.4 t/s · 3420 MiB</text><rect x="36" y="220" width="888" height="52" rx="10" fill="#111827" stroke="#1f2937"/><text x="52" y="242" fill="#f1f5f9" font-family="Inter,Segoe UI,sans-serif" font-size="13" font-weight="600">Qwen3VL-8B-Instruct</text><text x="52" y="260" fill="#94a3b8" font-family="monospace" font-size="11">Q4_K_M · 4.7 GB · vulkan</text><rect x="330" y="241" width="200" height="10" rx="5" fill="#1e293b"/><rect x="330" y="241" width="110" height="10" rx="5" fill="#3b82f6"/><text x="544" y="250" fill="#e2e8f0" font-family="monospace" font-size="12" font-weight="700">12.6 t/s</text><text x="908" y="250" text-anchor="end" fill="#94a3b8" font-family="monospace" font-size="11">390 ms · 94.5 t/s · 6840 MiB</text><rect x="36" y="282" width="888" height="52" rx="10" fill="#111827" stroke="#1f2937"/><text x="52" y="304" fill="#f1f5f9" font-family="Inter,Segoe UI,sans-serif" font-size="13" font-weight="600">Gemma-4-26B-A4B-It</text><text x="52" y="322" fill="#94a3b8" font-family="monospace" font-size="11">UD-IQ4_XS · 12.7 GB · vulkan</text><rect x="330" y="303" width="200" height="10" rx="5" fill="#1e293b"/><rect x="330" y="303" width="75" height="10" rx="5" fill="#3b82f6"/><text x="544" y="312" fill="#e2e8f0" font-family="monospace" font-size="12" font-weight="700">8.6 t/s</text><text x="908" y="312" text-anchor="end" fill="#94a3b8" font-family="monospace" font-size="11">740 ms · 38.2 t/s · 10960 MiB</text><text x="36" y="378" fill="#64748b" font-family="Inter,Segoe UI,sans-serif" font-size="11">100% Local · Zero Telemetry · Zero PII</text></svg>`;
    useArenaStore.setState({
      runs: [sampleRun],
      activeRunId: sampleRun.id,
      scorecardOpen: state === "scorecard",
      scorecardBundle: {
        scorecard: {
          schemaVersion: "1.0",
          generatedDate: "2026-12-28",
          openlokaVersion: "0.5.1",
          hardware: hw,
          maxTokens: 512,
          thinkingBudget: "off",
          entries: sampleRun.entries.map((e) => ({
            modelName: e.modelName,
            quant: e.quant,
            fileSizeGb: Math.round((e.fileSizeBytes / 1073741824) * 10) / 10,
            backend: e.backend,
            engineVersion: e.engineVersion,
            loadTimeMs: e.loadTimeMs,
            ttftMs: e.ttftMs,
            promptTokens: e.promptTokens,
            completionTokens: e.completionTokens,
            promptTokensPerSec: e.promptTokensPerSec,
            decodeTokensPerSec: e.decodeTokensPerSec,
            peakVramMb: e.peakVramMb,
            peakRamMb: e.peakRamMb,
          })),
          privacyGuarantee: "Zero PII",
        },
        markdown:
          "## OpenLoka Anonymous Hardware Scorecard\n\n- **GPU**: Intel(R) Arc(TM) 140T GPU (18.0 GB UMA)\n- **CPU**: Intel Core Ultra 9 285H (16 cores, 6 P-cores) | **RAM**: 31 GB\n\n| Model | Quant | Decode | TTFT |\n| :--- | :--- | ---: | ---: |\n| Qwen3-4B-Instruct | `Q4_K_M` | **22.8 t/s** | 210 ms |\n| Qwen3VL-8B-Instruct | `Q4_K_M` | **12.6 t/s** | 390 ms |\n| Gemma-4-26B-A4B-It | `UD-IQ4_XS` | **8.6 t/s** | 740 ms |",
        svg,
      },
    });
    return;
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

  if (tab === "chat" && (applyChatWorkbenchPreview(state) || applyChatRagPreview(state))) {
    return;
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
          citations: [],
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
          citations: [],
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
              { text: "OpenLoka Local Studio", confidence: 0.99, bbox: [120, 110, 420, 56] },
              { text: "100% 離線隱私文字擷取", confidence: 0.97, bbox: [120, 210, 380, 48] },
            ],
            fullText: "OpenLoka Local Studio\n100% 離線隱私文字擷取",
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
