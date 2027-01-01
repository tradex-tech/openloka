import { useChatStore } from "@/features/chat/useChatStore";
import { useProjectRagStore } from "@/features/chat/rag/useProjectRagStore";
import { useWorkbenchStore } from "@/features/chat/workbench/useWorkbenchStore";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";

const GIB = 1024 ** 3;

export function applyChatWorkbenchPreview(state: string): boolean {
  if (
    state !== "workbench_idle" &&
    state !== "workbench_empty" &&
    state !== "workbench_running"
  ) {
    return false;
  }

  const now = Date.now();
  const baseLanes = {
    gpuDeviceName: "Intel(R) Arc(TM) 140T GPU (16GB)",
    gpuShortName: "Arc 140T",
    gpuUnifiedMemory: true,
    gpuBudgetBytes: Math.round(16.4 * GIB),
    gpuHolder: null as string | null,
    gpuActiveLabel: null as string | null,
    gpuPlacementMode: null as string | null,
    gpuBackend: null as string | null,
    pcoreCount: 6,
    auxAcceleratorKind: "cpu_pcore" as const,
    npuDeviceName: "Intel(R) AI Boost" as string | null,
    auxActive: false,
    auxActiveTask: null as string | null,
    auxLastTask: null as string | null,
    auxLastElapsedMs: null as number | null,
    nvmeStreamActive: false,
    ioringMoeActive: false,
    ramTotalBytes: Math.round(31.4 * GIB),
    ramAvailableBytes: Math.round(18.6 * GIB),
    kvCachedCount: 3,
    kvCachedBytes: 256_901_120,
  };

  const sampleModels = [
    {
      id: "wb-gemma-26b",
      displayName: "Gemma-4-26B-A4B-It",
      path: "C:\\models\\gemma-4-26b-a4b-it-UD-IQ4_XS.gguf",
      sourceType: "downloaded" as const,
      directoryId: null,
      architecture: "gemma4",
      quantLabel: "UD-IQ4_XS",
      quantQualityTier: "dynamic_imatrix" as const,
      fileSizeBytes: Math.round(12.7 * GIB),
      shardCount: 1,
      isMoe: true,
      blockCount: 42,
      expertCount: 128,
      maxContextLen: 32768,
      metadata: null,
      lastUsedAt: now - 3600_000,
      createdAt: now - 86400_000,
      trustTier: "verified" as const,
      sha256Verified: true,
      templateAuditStatus: "clean",
      forceSafeTemplate: false,
      traits: [],
    },
    {
      id: "wb-qwen3vl-8b",
      displayName: "Qwen3VL-8B-Instruct",
      path: "C:\\models\\Qwen3VL-8B-Instruct-Q4_K_M.gguf",
      sourceType: "downloaded" as const,
      directoryId: null,
      architecture: "qwen3vl",
      quantLabel: "Q4_K_M",
      quantQualityTier: "balanced_recommended" as const,
      fileSizeBytes: Math.round(4.7 * GIB),
      shardCount: 1,
      isMoe: false,
      blockCount: 36,
      expertCount: null,
      maxContextLen: 32768,
      metadata: null,
      lastUsedAt: now - 7200_000,
      createdAt: now - 172800_000,
      trustTier: "verified" as const,
      sha256Verified: true,
      templateAuditStatus: "clean",
      forceSafeTemplate: false,
      traits: [],
    },
    {
      id: "wb-qwen3-4b",
      displayName: "Qwen3-4B-Instruct",
      path: "C:\\models\\Qwen3-4B-Instruct-Q4_K_M.gguf",
      sourceType: "downloaded" as const,
      directoryId: null,
      architecture: "qwen3",
      quantLabel: "Q4_K_M",
      quantQualityTier: "balanced_recommended" as const,
      fileSizeBytes: Math.round(2.3 * GIB),
      shardCount: 1,
      isMoe: false,
      blockCount: 36,
      expertCount: null,
      maxContextLen: 32768,
      metadata: null,
      lastUsedAt: now - 14400_000,
      createdAt: now - 259200_000,
      trustTier: "verified" as const,
      sha256Verified: true,
      templateAuditStatus: "clean",
      forceSafeTemplate: false,
      traits: [],
    },
  ];

  const sampleEngine = {
    id: "llama-vulkan-b13733",
    kind: "llama.cpp" as const,
    version: "b13733",
    backend: "vulkan" as const,
    binaryPath: "C:\\OpenLoka\\engines\\llama.cpp_b13733_vulkan\\llama-server.exe",
    sha256: null,
    isActive: true,
    installedAtMs: now - 86400_000,
  };

  useChatStore.setState({
    messages: [],
    streamingRequestId: null,
    streamingContent: "",
    streamingThinking: "",
    streamingToolEvents: [],
    error: null,
  });

  if (state === "workbench_empty") {
    useWorkbenchStore.setState({
      models: [],
      engines: [],
      loaded: true,
      scanning: false,
      lastScanSummary: null,
      scanError: null,
    });
    useRuntimeStore.setState({
      status: {
        state: "idle",
        activeModelId: null,
        activeModelName: null,
        activeEngineId: null,
        activeProfile: null,
        plan: null,
        lastError: null,
        idleSecondsRemaining: null,
        supportsVision: false,
      },
      lanes: baseLanes,
    });
    return true;
  }

  useWorkbenchStore.setState({
    models: sampleModels,
    engines: [sampleEngine],
    loaded: true,
    scanning: false,
    lastScanSummary: null,
    scanError: null,
  });

  if (state === "workbench_idle") {
    useRuntimeStore.setState({
      status: {
        state: "idle",
        activeModelId: null,
        activeModelName: null,
        activeEngineId: sampleEngine.id,
        activeProfile: null,
        plan: null,
        lastError: null,
        idleSecondsRemaining: null,
        supportsVision: false,
      },
      lanes: baseLanes,
    });
    return true;
  }

  // workbench_running
  const projectId = "wb-proj-active";
  useChatStore.setState({
    projects: [
      {
        id: projectId,
        name: "2026 合約與技術規範",
        systemPrompt: null,
        createdAt: now - 86400_000,
        updatedAt: now - 3600_000,
      },
    ],
    conversations: [
      {
        id: "wb-conv-active",
        projectId,
        title: "新對話",
        modelId: sampleModels[0].id,
        systemPrompt: null,
        createdAt: now - 60_000,
        updatedAt: now - 60_000,
      },
    ],
    activeConversationId: "wb-conv-active",
  });
  useProjectRagStore.setState({
    summariesByProject: {
      [projectId]: {
        projectId,
        documentCount: 3,
        readyDocumentCount: 3,
        parentBlockCount: 24,
        childChunkCount: 78,
        totalEstimatedTokens: 16_420,
        strictGrounding: true,
        recommendedTier: "hybrid_rerank",
        engineInstalled: true,
      },
    },
  });
  useRuntimeStore.setState({
    status: {
      state: "running",
      activeModelId: sampleModels[0].id,
      activeModelName: "Gemma-4-26B-A4B-It",
      activeEngineId: sampleEngine.id,
      activeProfile: null,
      plan: {
        backend: "vulkan",
        selectedGpuIndex: 0,
        mainGpuFlag: 0,
        isUnifiedMemory: true,
        contextLength: 8192,
        gpuLayers: 999,
        nCpuMoe: null,
        cpuMoeAll: false,
        flashAttention: true,
        kvCacheType: "q8_0",
        threads: 6,
        threadsBatch: 16,
        batchSize: 512,
        ubatchSize: 256,
        parallelSlots: 1,
        cacheReuse: 256,
        swaFull: true,
        mmap: false,
        estimatedKvCacheBytes: Math.round(0.6 * GIB),
        estimatedGpuBytes: Math.round(13.8 * GIB),
        estimatedRamBytes: Math.round(1.2 * GIB),
        safeGpuBudgetBytes: Math.round(16.4 * GIB),
        safeRamBudgetBytes: Math.round(24.0 * GIB),
        osReserveBytes: 4 * GIB,
        totalSystemRamBytes: Math.round(31.4 * GIB),
        experienceRating: "fast",
        warnings: [],
        profile: {
          profileId: "gemma4",
          temperature: 0.7,
          topP: 0.95,
          topK: 40,
          minP: 0.05,
          repeatPenalty: 1.05,
          stripHistoryThinking: true,
        },
        fallbackLevel: 0,
        draftModelPath: null,
        moeCacheFit: true,
        moeCacheMib: null,
        moeCacheCpuShare: null,
        specType: null,
        specDraftNMax: null,
        specDraftPMin: null,
        specDraftKvType: null,
        slotSavePath: null,
        memoryTierMode: "gpu_resident",
        tensorOverrides: [],
        kvCacheTypeV: null,
        loadMode: "none",
        lazyMode: null,
        mmprojPath: null,
        imageMaxTokens: null,
        chatTemplateOverride: null,
        noWarmup: false,
        ctxCheckpoints: 4,
        cacheRamMib: 512,
        plePath: null,
        cliArgs: [],
      },
      lastError: null,
      idleSecondsRemaining: null,
      supportsVision: false,
    },
    lanes: {
      ...baseLanes,
      gpuHolder: "llm",
      gpuActiveLabel: "Gemma-4-26B-A4B-It",
      gpuPlacementMode: "uma_direct",
      gpuBackend: "vulkan",
      auxActive: false,
      auxActiveTask: null,
      auxLastTask: "rag_query",
      auxLastElapsedMs: 131,
      ramAvailableBytes: Math.round(12.2 * GIB),
    },
  });
  return true;
}
