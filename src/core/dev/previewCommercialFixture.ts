import type { NavId } from "@/app/navRegistry";
import { useHardwarePreviewStore } from "@/features/hardware/HardwareEnginesPage";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import {
  DEFAULT_RUNTIME_CONTEXT,
  useRuntimeContextStore,
} from "@/features/settings/useRuntimeContextStore";

const OEM_SAMPLE_LOGO_SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none"><rect x="3" y="3" width="26" height="26" rx="7" fill="#0f172a" stroke="#38bdf8" stroke-width="2"/><path d="M10 21L16 10L22 21H18.5L16 16.2L13.5 21H10Z" fill="#38bdf8"/></svg>`;

export function applyCommercialPreview(
  tab: string,
  state: string,
  setActiveNav: (nav: NavId) => void,
): boolean {
  if (state === "enterprise_locked") {
    useRuntimeContextStore.setState({
      hydrated: true,
      context: {
        brand: DEFAULT_RUNTIME_CONTEXT.brand,
        entitlements: {
          edition: "enterprise",
          licenseState: { status: "valid" },
          licensedTo: "Tradex Legal & Compliance Division",
          maxSeats: 150,
          expiresAtMs: 1_924_905_600_000,
          enterprisePolicyEnabled: true,
          sharedKbEnabled: true,
          complianceAuditEnabled: true,
          whiteLabelEnabled: false,
        },
        effectivePolicy: {
          ...DEFAULT_RUNTIME_CONTEXT.effectivePolicy,
          allowRemoteDownloads: false,
          requireSha256: true,
          allowUnverifiedLocalModels: false,
          forceRagStrictGrounding: true,
          mcpPolicy: "disabled",
          gatewayPolicy: "loopback_require_key",
          auditDetailLevel: "metadata_only",
          hiddenNavTabs: ["studio", "benchmark"],
        },
        lockedKeys: [
          { key: "allowRemoteDownloads", source: "os_group_policy", reason: null },
          { key: "forceRagStrictGrounding", source: "os_group_policy", reason: null },
          { key: "mcpPolicy", source: "os_group_policy", reason: null },
          { key: "gatewayPolicy", source: "enterprise_policy_file", reason: null },
          { key: "hiddenNavTabs", source: "enterprise_policy_file", reason: null },
        ],
        knowledgeSources: [
          {
            sourceId: "shared:legal-2026",
            label: "企業法務標準合約規範庫",
            kind: "shared_read_only",
            docCount: 48,
            totalEstimatedTokens: 92_400,
            embeddingModelId: "granite-embedding-97m-r2-int8",
            embeddingDim: 384,
            compatibility: "compatible",
            version: "2026.4",
            readOnly: true,
            originPath: "\\\\nas\\legal\\contracts_2026.loka-kb",
          },
        ],
      },
    });
    setActiveNav(tab === "chat" ? "chat" : "settings");
    return true;
  }

  if (state === "oem_branded") {
    useRuntimeContextStore.setState({
      hydrated: true,
      context: {
        brand: {
          ...DEFAULT_RUNTIME_CONTEXT.brand,
          brandId: "apex-aipc",
          productName: "Apex AI Workstation",
          publisherName: "Apex Industrial Systems Inc.",
          websiteUrl: "https://apex-workstation.example",
          repositoryUrl: null,
          supportEmail: "support@apex-workstation.example",
          supportPhone: "+1-800-555-0199",
          copyrightNotice: "Copyright © 2026 Apex Industrial Systems Inc.",
          licenseLabel: "Commercial OEM Edition",
          customLogoSvg: OEM_SAMPLE_LOGO_SVG,
          bundleIdentifier: "com.apex.aiworkstation",
          dataDirName: "ApexAIWorkstation",
          policyRegistryKey: "ApexAIWorkstation",
          virtualModelNamespace: "apex",
          showCommunityLinks: false,
          enableLegacyOpenloomMigration: false,
        },
        entitlements: {
          edition: "oem",
          licenseState: { status: "valid" },
          licensedTo: "Apex AI PC Preload",
          maxSeats: null,
          expiresAtMs: null,
          enterprisePolicyEnabled: true,
          sharedKbEnabled: true,
          complianceAuditEnabled: false,
          whiteLabelEnabled: true,
        },
        effectivePolicy: {
          ...DEFAULT_RUNTIME_CONTEXT.effectivePolicy,
          showCommunityLinks: false,
          hiddenNavTabs: ["benchmark"],
        },
        lockedKeys: [],
        knowledgeSources: [],
      },
    });
    setActiveNav(tab === "settings" ? "settings" : "chat");
    return true;
  }

  if (tab === "hardware" && state === "v07_accelerators") {
    const gib = 1024 ** 3;
    useHardwarePreviewStore.setState({
      previewSnapshot: {
        os: "Windows 11 Pro (26300)",
        arch: "x86_64",
        cpuBrand: "Intel(R) Core(TM) Ultra 9 285H",
        physicalCores: 16,
        pCoreCount: 6,
        logicalCores: 16,
        totalRamBytes: Math.round(31.4 * gib),
        freeRamBytes: Math.round(18.6 * gib),
        gpus: [
          {
            index: 0,
            name: "Intel(R) Arc(TM) 140T GPU (16GB)",
            vendorId: 0x8086,
            deviceId: 0x7d55,
            dedicatedVramBytes: Math.round(0.125 * gib),
            sharedSystemMemoryBytes: Math.round(17.9 * gib),
            isIntegrated: true,
            isSoftwareAdapter: false,
          },
        ],
        selectedGpuIndex: 0,
        availableBackends: ["vulkan", "cpu"],
        recommendedBackend: "vulkan",
        capturedAtMs: Date.now(),
        commitTotalBytes: Math.round(36.0 * gib),
        commitAvailableBytes: Math.round(22.5 * gib),
      },
      previewNpu: {
        hardwareDetected: true,
        deviceName: "Intel(R) AI Boost",
        runtimeInstalled: true,
        fp16ModelsInstalled: true,
        enabled: true,
        compiledBlobsReady: true,
        activeLane: "intel_npu_openvino",
        bundleSizeBytes: 282_796_359,
        fallbackReason: null,
      },
      previewIoRing: {
        osIoringSupported: true,
        negotiatedIoringVersion: 300,
        pluginCompiled: true,
        pluginPath: "builtin://ggml-ioring-moe-qd24",
        enabled: true,
        sentinelVerified: true,
        queueDepth: 24,
        hotCacheBudgetMib: 512,
        measuredIoringGbps: 3.54,
        measuredMmapGbps: 0.52,
        speedupRatio: 6.82,
        fallbackEngineId: "official_llama_cpp",
        lastFallbackReason: null,
      },
      previewEngines: [
        {
          id: "llama.cpp:b13733:vulkan",
          kind: "llama.cpp",
          version: "b13733",
          backend: "vulkan",
          binaryPath: "C:\\Users\\user\\AppData\\Local\\OpenLoka\\engines\\llama-server.exe",
          sha256: null,
          isActive: true,
          installedAtMs: Date.now() - 86_400_000,
        },
      ],
    });
    useRuntimeStore.setState({
      lanes: {
        gpuDeviceName: "Intel(R) Arc(TM) 140T GPU (16GB)",
        gpuShortName: "Arc 140T",
        gpuUnifiedMemory: true,
        gpuBudgetBytes: Math.round(16.4 * gib),
        gpuHolder: null,
        gpuActiveLabel: null,
        gpuPlacementMode: null,
        gpuBackend: null,
        pcoreCount: 6,
        auxAcceleratorKind: "intel_npu_openvino",
        npuDeviceName: "Intel(R) AI Boost",
        auxActive: false,
        auxActiveTask: null,
        auxLastTask: "rag_watch_sync",
        auxLastElapsedMs: 38,
        nvmeStreamActive: false,
        ioringMoeActive: true,
        ramTotalBytes: Math.round(31.4 * gib),
        ramAvailableBytes: Math.round(18.6 * gib),
        kvCachedCount: 3,
        kvCachedBytes: 256_901_120,
      },
    });
    setActiveNav("hardware");
    return true;
  }

  return false;
}
