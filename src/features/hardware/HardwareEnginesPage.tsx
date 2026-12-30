import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";
import { Card } from "@/core/components/Card";
import { MemoryTierBar } from "@/core/components/MemoryTierBar";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  BackendKind,
  BenchmarkResult,
  EngineRecord,
  EngineReleaseInfo,
  HardwareCalibrationProfile,
  HardwareSnapshot,
  IoRingMoeStatus,
  NpuAcceleratorStatus,
  StudioEngineStatus,
} from "@/core/types/ipc";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { useRuntimeContextStore } from "@/features/settings/useRuntimeContextStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { HardwareBenchmarksSection } from "./HardwareBenchmarksSection";
import { HardwareCard } from "./HardwareCard";
import { HardwareDeepAcceleratorsCard } from "./HardwareDeepAcceleratorsCard";
import {
  type EngineInstallProgressEvent,
  LlamaEngineManagerCard,
} from "./LlamaEngineManagerCard";
import { StudioEnginesTableCard } from "./StudioEnginesTableCard";

interface DeepAccelPreviewState {
  previewSnapshot: HardwareSnapshot | null;
  previewNpu: NpuAcceleratorStatus | null;
  previewIoRing: IoRingMoeStatus | null;
  previewEngines: EngineRecord[];
}

export const useHardwarePreviewStore = create<DeepAccelPreviewState>(() => ({
  previewSnapshot: null,
  previewNpu: null,
  previewIoRing: null,
  previewEngines: [],
}));

export function HardwareEnginesPage() {
  const { t } = useTranslation();
  const runtimeStatus = useRuntimeStore((s) => s.status);
  const refreshLanes = useRuntimeStore((s) => s.refreshLanes);
  const allowRemoteDownloads = useRuntimeContextStore(
    (s) => s.context.effectivePolicy.allowRemoteDownloads,
  );
  const previewState = useHardwarePreviewStore();

  const [snapshot, setSnapshot] = useState<HardwareSnapshot | null>(previewState.previewSnapshot);
  const [liveVram, setLiveVram] = useState<{ usedBytes: number; budgetBytes: number } | null>(null);
  const [hwLoading, setHwLoading] = useState(previewState.previewSnapshot === null);
  const [hwError, setHwError] = useState<string | null>(null);

  const [npuStatus, setNpuStatus] = useState<NpuAcceleratorStatus | null>(previewState.previewNpu);
  const [npuInstalling, setNpuInstalling] = useState(false);
  const [npuProgressPct, setNpuProgressPct] = useState<number | null>(null);
  const [ioringStatus, setIoringStatus] = useState<IoRingMoeStatus | null>(
    previewState.previewIoRing,
  );
  const [ioringBenchmarking, setIoringBenchmarking] = useState(false);

  const [installed, setInstalled] = useState<EngineRecord[]>(previewState.previewEngines);
  const [studioEngines, setStudioEngines] = useState<StudioEngineStatus[]>([]);
  const [studioBusy, setStudioBusy] = useState<string | null>(null);
  const [studioMsg, setStudioMsg] = useState<string | null>(null);
  const [releases, setReleases] = useState<EngineReleaseInfo[]>([]);
  const [fetching, setFetching] = useState(false);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [progress, setProgress] = useState<EngineInstallProgressEvent | null>(null);

  const [benchRunning, setBenchRunning] = useState(false);
  const [benchResult, setBenchResult] = useState<BenchmarkResult | null>(null);
  const [benchError, setBenchError] = useState<string | null>(null);

  const [calibration, setCalibration] = useState<HardwareCalibrationProfile | null>(null);
  const [calibrating, setCalibrating] = useState(false);
  const [calError, setCalError] = useState<string | null>(null);

  const translateErr = useCallback(
    (err: unknown): string => {
      if (isAppErrorPayload(err)) {
        const key = `errors.${err.code}`;
        const translated = t(key);
        return translated === key ? err.message : translated;
      }
      return t("errors.ERR_INTERNAL");
    },
    [t],
  );

  const loadAll = useCallback(async () => {
    if (!isTauriRuntime()) {
      setHwLoading(false);
      return;
    }
    setHwLoading(true);
    setHwError(null);
    try {
      const [snap, engines, mem, sdStatuses, cal, npu, ioring] = await Promise.all([
        tauriClient.getHardwareSnapshot(),
        tauriClient.listEngines(),
        tauriClient.refreshMemory(),
        tauriClient.studioListEngineStatuses().catch(() => [] as StudioEngineStatus[]),
        tauriClient.getHardwareCalibration().catch(() => null),
        tauriClient.getNpuAcceleratorStatus().catch(() => null),
        tauriClient.getIoRingMoeStatus().catch(() => null),
      ]);
      setSnapshot(snap);
      setInstalled(engines);
      setStudioEngines(sdStatuses);
      setCalibration(cal);
      setNpuStatus(npu);
      setIoringStatus(ioring);
      if (mem.gpuVramUsedBytes !== null && mem.gpuVramBudgetBytes !== null) {
        setLiveVram({ usedBytes: mem.gpuVramUsedBytes, budgetBytes: mem.gpuVramBudgetBytes });
      }
    } catch (err) {
      setHwError(translateErr(err));
    } finally {
      setHwLoading(false);
    }
  }, [translateErr]);

  useEffect(() => {
    if (previewState.previewSnapshot) {
      setSnapshot(previewState.previewSnapshot);
      setNpuStatus(previewState.previewNpu);
      setIoringStatus(previewState.previewIoRing);
      setInstalled(previewState.previewEngines);
      setHwLoading(false);
    }
  }, [previewState]);

  useEffect(() => {
    void loadAll();
    if (!isTauriRuntime()) return undefined;
    let unEngine: (() => void) | undefined;
    let unNpu: (() => void) | undefined;
    void tauriClient
      .listen<EngineInstallProgressEvent>("engine://install-progress", (payload) => {
        setProgress(payload.phase === "done" ? null : payload);
      })
      .then((fn) => {
        unEngine = fn;
      });
    void tauriClient
      .listen<{ phase: string; percent: number }>("npu://install-progress", (payload) => {
        setNpuProgressPct(payload.phase === "done" ? null : payload.percent);
      })
      .then((fn) => {
        unNpu = fn;
      });
    return () => {
      unEngine?.();
      unNpu?.();
    };
  }, [loadAll]);

  const handleInstallNpu = async () => {
    if (!isTauriRuntime() || npuInstalling) return;
    setNpuInstalling(true);
    setEngineError(null);
    try {
      setNpuStatus(await tauriClient.installNpuAccelerator());
      void refreshLanes(true);
    } catch (err) {
      setEngineError(translateErr(err));
    } finally {
      setNpuInstalling(false);
      setNpuProgressPct(null);
    }
  };

  const handleToggleNpu = async (enabled: boolean) => {
    if (!isTauriRuntime()) {
      setNpuStatus((prev) =>
        prev
          ? {
              ...prev,
              enabled,
              activeLane:
                enabled && prev.runtimeInstalled && prev.fp16ModelsInstalled
                  ? "intel_npu_openvino"
                  : "cpu_pcore",
            }
          : prev,
      );
      return;
    }
    try {
      setNpuStatus(await tauriClient.setNpuAcceleratorEnabled(enabled));
      void refreshLanes(true);
    } catch (err) {
      setEngineError(translateErr(err));
    }
  };

  const handleToggleIoRing = async (enabled: boolean) => {
    if (!isTauriRuntime()) {
      setIoringStatus((prev) => (prev ? { ...prev, enabled } : prev));
      return;
    }
    try {
      setIoringStatus(await tauriClient.setIoRingMoeEnabled(enabled));
      void refreshLanes(true);
    } catch (err) {
      setEngineError(translateErr(err));
    }
  };

  const handleBenchmarkIoRing = async () => {
    if (!isTauriRuntime() || ioringBenchmarking) return;
    setIoringBenchmarking(true);
    setEngineError(null);
    try {
      setIoringStatus(await tauriClient.benchmarkIoRingMoe());
    } catch (err) {
      setEngineError(translateErr(err));
    } finally {
      setIoringBenchmarking(false);
    }
  };

  const handleRefreshMemory = async () => {
    try {
      const reading = await tauriClient.refreshMemory();
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              totalRamBytes: reading.totalRamBytes,
              freeRamBytes: reading.freeRamBytes,
              capturedAtMs: reading.capturedAtMs,
            }
          : prev,
      );
      if (reading.gpuVramUsedBytes !== null && reading.gpuVramBudgetBytes !== null) {
        setLiveVram({ usedBytes: reading.gpuVramUsedBytes, budgetBytes: reading.gpuVramBudgetBytes });
      }
    } catch (err) {
      setHwError(translateErr(err));
    }
  };

  const showRunningPlan = runtimeStatus.state === "running" && runtimeStatus.plan !== null;

  return (
    <div className="mx-auto max-w-[1120px] space-y-5">
      <HardwareCard
        snapshot={snapshot}
        loading={hwLoading}
        error={hwError}
        liveVram={liveVram}
        onRefreshMemory={() => void handleRefreshMemory()}
      />

      {showRunningPlan && runtimeStatus.plan && (
        <Card className="p-4">
          <MemoryTierBar plan={runtimeStatus.plan} />
        </Card>
      )}

      <HardwareDeepAcceleratorsCard
        npuStatus={npuStatus}
        npuInstalling={npuInstalling}
        npuProgressPct={npuProgressPct}
        ioringStatus={ioringStatus}
        ioringBenchmarking={ioringBenchmarking}
        allowRemoteDownloads={allowRemoteDownloads}
        onInstallNpu={() => void handleInstallNpu()}
        onToggleNpu={(en) => void handleToggleNpu(en)}
        onToggleIoRing={(en) => void handleToggleIoRing(en)}
        onBenchmarkIoRing={() => void handleBenchmarkIoRing()}
      />

      <LlamaEngineManagerCard
        installed={installed}
        releases={releases}
        fetching={fetching}
        engineError={engineError}
        progress={progress}
        defaultBackend={snapshot?.recommendedBackend ?? "vulkan"}
        onFetchReleases={() => {
          setFetching(true);
          setEngineError(null);
          void tauriClient
            .fetchAvailableEngineReleases("llama.cpp")
            .then((list) => setReleases(list.slice(0, 12)))
            .catch((err) => setEngineError(translateErr(err)))
            .finally(() => setFetching(false));
        }}
        onInstallRelease={(rel) => {
          setEngineError(null);
          void tauriClient
            .installEngine(rel.releaseId, rel.backend)
            .then(() => tauriClient.listEngines())
            .then(setInstalled)
            .catch((err) => setEngineError(translateErr(err)))
            .finally(() => setProgress(null));
        }}
        onSetActive={(id) => {
          setEngineError(null);
          void tauriClient
            .setActiveEngine(id)
            .then(() => tauriClient.listEngines())
            .then(setInstalled)
            .catch((err) => setEngineError(translateErr(err)));
        }}
        onImportZip={async (zipPath: string, backend: BackendKind) => {
          if (!zipPath.trim()) {
            setEngineError(t("errors.ERR_INVALID_ARGUMENT"));
            return false;
          }
          setEngineError(null);
          try {
            await tauriClient.importEngineZip(zipPath.trim(), backend);
            setInstalled(await tauriClient.listEngines());
            return true;
          } catch (err) {
            setEngineError(translateErr(err));
            return false;
          }
        }}
      />

      <StudioEnginesTableCard
        recommendedBackend={snapshot?.recommendedBackend ?? "vulkan"}
        studioEngines={studioEngines}
        studioBusy={studioBusy}
        studioMsg={studioMsg}
        onInstallSdcpp={() => {
          if (!isTauriRuntime()) return;
          setStudioBusy("sd.cpp");
          setStudioMsg(null);
          void tauriClient
            .studioInstallSdcppEngine(snapshot?.recommendedBackend ?? "vulkan")
            .then(() => tauriClient.studioListEngineStatuses())
            .then(setStudioEngines)
            .catch((err) => setStudioMsg(translateErr(err)))
            .finally(() => setStudioBusy(null));
        }}
        onInstallTool={(kind) => {
          if (!isTauriRuntime()) return;
          setStudioBusy(kind);
          setStudioMsg(null);
          void tauriClient
            .studioInstallToolRuntime(kind)
            .then(() => tauriClient.studioListEngineStatuses())
            .then((list) => {
              setStudioEngines(list);
              setStudioMsg(t("engines.studioToolReady", { kind: kind.toUpperCase() }));
            })
            .catch((err) => setStudioMsg(translateErr(err)))
            .finally(() => setStudioBusy(null));
        }}
      />

      <HardwareBenchmarksSection
        hasInstalledEngine={installed.length > 0}
        isTauri={isTauriRuntime()}
        modelRunning={runtimeStatus.state === "running"}
        calibration={calibration}
        calibrating={calibrating}
        calError={calError}
        onRunCalibration={() => {
          setCalibrating(true);
          setCalError(null);
          void tauriClient
            .runHardwareCalibration()
            .then(setCalibration)
            .catch((err) => setCalError(translateErr(err)))
            .finally(() => setCalibrating(false));
        }}
        benchResult={benchResult}
        benchRunning={benchRunning}
        benchError={benchError}
        onRunBenchmark={() => {
          setBenchRunning(true);
          setBenchError(null);
          void tauriClient
            .runQuickBenchmark()
            .then(setBenchResult)
            .catch((err) => setBenchError(translateErr(err)))
            .finally(() => setBenchRunning(false));
        }}
      />
    </div>
  );
}
