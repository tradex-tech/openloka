import type {
  BackendKind,
  ComputeLanesSnapshot,
  DraftPairCandidate,
  DualBrainConfig,
  EngineKind,
  EngineRecord,
  EngineReleaseInfo,
  GatewayStatus,
  HardwareBudgetSummary,
  HardwareCalibrationProfile,
  HardwareSnapshot,
  InspectAndPlanResult,
  IoRingMoeStatus,
  MemoryReading,
  MemoryUsageReport,
  MirrorId,
  NpuAcceleratorStatus,
  PlanOverrides,
  RuntimeContextSnapshot,
} from "@/core/types/ipc";
import { callIpc } from "./invoke";

export const systemClient = {
  // Hardware
  getHardwareSnapshot(): Promise<HardwareSnapshot> {
    return callIpc<HardwareSnapshot>("get_hardware_snapshot");
  },
  getHardwareBudget(): Promise<HardwareBudgetSummary> {
    return callIpc<HardwareBudgetSummary>("get_hardware_budget");
  },
  refreshMemory(): Promise<MemoryReading> {
    return callIpc<MemoryReading>("refresh_memory");
  },
  getTopMemoryProcesses(limit = 8): Promise<MemoryUsageReport> {
    return callIpc<MemoryUsageReport>("get_top_memory_processes", { limit });
  },
  inspectGgufAndPlan(
    path: string,
    overrides?: PlanOverrides,
  ): Promise<InspectAndPlanResult> {
    return callIpc<InspectAndPlanResult>("inspect_gguf_and_plan", {
      path,
      overrides: overrides ?? null,
    });
  },
  getHardwareCalibration(): Promise<HardwareCalibrationProfile | null> {
    return callIpc<HardwareCalibrationProfile | null>("get_hardware_calibration");
  },
  runHardwareCalibration(modelId?: string): Promise<HardwareCalibrationProfile> {
    return callIpc<HardwareCalibrationProfile>("run_hardware_calibration", {
      modelId: modelId ?? null,
    });
  },
  listCompatibleDrafters(modelId: string): Promise<DraftPairCandidate[]> {
    return callIpc<DraftPairCandidate[]>("list_compatible_drafters", { modelId });
  },
  getDualBrainConfig(): Promise<DualBrainConfig> {
    return callIpc<DualBrainConfig>("get_dual_brain_config");
  },
  getComputeLanesSnapshot(forceRefresh = false): Promise<ComputeLanesSnapshot> {
    return callIpc<ComputeLanesSnapshot>("get_compute_lanes_snapshot", {
      forceRefresh,
    });
  },
  setDualBrainConfig(config: DualBrainConfig): Promise<void> {
    return callIpc<void>("set_dual_brain_config", { config });
  },

  // v0.7 Deep Accelerators (Intel NPU OpenVINO FP16 + Windows 11 IoRing QD=24 MoE)
  getNpuAcceleratorStatus(): Promise<NpuAcceleratorStatus> {
    return callIpc<NpuAcceleratorStatus>("get_npu_accelerator_status");
  },
  installNpuAccelerator(mirror?: MirrorId): Promise<NpuAcceleratorStatus> {
    return callIpc<NpuAcceleratorStatus>("install_npu_accelerator", {
      mirror: mirror ?? null,
    });
  },
  setNpuAcceleratorEnabled(enabled: boolean): Promise<NpuAcceleratorStatus> {
    return callIpc<NpuAcceleratorStatus>("set_npu_accelerator_enabled", {
      enabled,
    });
  },
  getIoRingMoeStatus(): Promise<IoRingMoeStatus> {
    return callIpc<IoRingMoeStatus>("get_ioring_moe_status");
  },
  setIoRingMoeEnabled(enabled: boolean): Promise<IoRingMoeStatus> {
    return callIpc<IoRingMoeStatus>("set_ioring_moe_enabled", { enabled });
  },
  benchmarkIoRingMoe(): Promise<IoRingMoeStatus> {
    return callIpc<IoRingMoeStatus>("benchmark_ioring_moe");
  },

  // Engine
  listEngines(): Promise<EngineRecord[]> {
    return callIpc<EngineRecord[]>("list_engines");
  },
  fetchAvailableEngineReleases(kind: EngineKind = "llama.cpp"): Promise<EngineReleaseInfo[]> {
    return callIpc<EngineReleaseInfo[]>("fetch_available_engine_releases", { kind });
  },
  installEngine(releaseId: string, backend: BackendKind): Promise<EngineRecord> {
    return callIpc<EngineRecord>("install_engine", { releaseId, backend });
  },
  importEngineZip(zipPath: string, backend: BackendKind): Promise<EngineRecord> {
    return callIpc<EngineRecord>("import_engine_zip", { zipPath, backend });
  },
  setActiveEngine(engineId: string): Promise<void> {
    return callIpc<void>("set_active_engine", { engineId });
  },

  // Gateway
  getGatewayStatus(): Promise<GatewayStatus> {
    return callIpc<GatewayStatus>("get_gateway_status");
  },
  updateGatewayConfig(params: {
    port: number;
    apiKey: string | null;
    idleUnloadMinutes: number;
    autoLoadEnabled?: boolean;
  }): Promise<GatewayStatus> {
    return callIpc<GatewayStatus>("update_gateway_config", params);
  },

  // Settings & Commercial Runtime Context
  getRuntimeContext(projectId?: string | null): Promise<RuntimeContextSnapshot> {
    return callIpc<RuntimeContextSnapshot>("get_runtime_context", {
      projectId: projectId ?? null,
    });
  },
  activateLicense(licensePayload?: string | null): Promise<RuntimeContextSnapshot> {
    return callIpc<RuntimeContextSnapshot>("activate_license", {
      licensePayload: licensePayload ?? null,
    });
  },
  exportComplianceAuditBundle(destPath: string): Promise<string> {
    return callIpc<string>("export_compliance_audit_bundle", { destPath });
  },
  getAllSettings(): Promise<Record<string, unknown>> {
    return callIpc<Record<string, unknown>>("get_all_settings");
  },
  setSetting(key: string, value: unknown): Promise<void> {
    return callIpc<void>("set_setting", { key, value });
  },
  openLogsDir(): Promise<void> {
    return callIpc<void>("open_logs_dir");
  },
};
