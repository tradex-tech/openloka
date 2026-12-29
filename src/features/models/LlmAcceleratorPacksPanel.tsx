import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";
import { SelectPopover } from "@/core/components/SelectPopover";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  LlmAcceleratorPack,
  LlmAcceleratorProgressEvent,
  LlmSpeculativeGateVerdict,
  ModelRecord,
} from "@/core/types/ipc";
import { useAppStore } from "@/features/settings/useAppStore";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import {
  type NormalizedAcceleratorItem,
  UnifiedAcceleratorPacksCard,
} from "./AcceleratorPacksCard";

const MIN_DENSE_TARGET_BYTES = 7 * 1024 * 1024 * 1024; // >= 7 GiB Dense (~12B-14B+)

interface LlmAcceleratorsPreviewState {
  packs: LlmAcceleratorPack[];
  verdicts: LlmSpeculativeGateVerdict[];
  models: ModelRecord[];
}

export const useLlmAcceleratorsStore = create<LlmAcceleratorsPreviewState>()(() => ({
  packs: [],
  verdicts: [],
  models: [],
}));

function matchesDenseTarget(pack: LlmAcceleratorPack, model: ModelRecord): boolean {
  if (model.isMoe || model.fileSizeBytes < MIN_DENSE_TARGET_BYTES) return false;
  if (pack.sizeBytes * 4 > model.fileSizeBytes) return false;
  return (model.architecture ?? "").trim().toLowerCase() === pack.targetArch.trim().toLowerCase();
}

export function LlmAcceleratorPacksPanel() {
  const { t } = useTranslation();
  const defaultMirror = useAppStore((s) => s.defaultMirror);
  const storePacks = useLlmAcceleratorsStore((s) => s.packs);
  const storeVerdicts = useLlmAcceleratorsStore((s) => s.verdicts);
  const storeModels = useLlmAcceleratorsStore((s) => s.models);

  const [installingId, setInstallingId] = useState<string | null>(null);
  const [progressPct, setProgressPct] = useState(0);
  const [verifyingSha, setVerifyingSha] = useState(false);
  const [verifyingGatePackId, setVerifyingGatePackId] = useState<string | null>(null);
  const [selectedTargetByPack, setSelectedTargetByPack] = useState<Record<string, string>>({});
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const reload = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [packs, verdicts, models] = await Promise.all([
        tauriClient.llmListAcceleratorPacks(),
        tauriClient.llmListSpeculativeVerdicts(),
        tauriClient.listModels(),
      ]);
      useLlmAcceleratorsStore.setState({ packs, verdicts, models });
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void reload();
    if (!isTauriRuntime()) return undefined;
    let unlistenProg: (() => void) | undefined;
    let unlistenGate: (() => void) | undefined;
    let unlistenModels: (() => void) | undefined;

    void tauriClient
      .listen<LlmAcceleratorProgressEvent>("hub://llm-accelerator-progress", (evt) => {
        setProgressPct(evt.percent ?? 0);
        setVerifyingSha(evt.phase === "verifying_sha256");
        if (evt.phase === "done") {
          setInstallingId(null);
          setVerifyingSha(false);
          void reload();
        }
      })
      .then((fn) => {
        unlistenProg = fn;
      });
    void tauriClient
      .listen<LlmSpeculativeGateVerdict>("runtime://speculative-gate", () => {
        void reload();
      })
      .then((fn) => {
        unlistenGate = fn;
      });
    void tauriClient
      .listen("hub://models-updated", () => {
        void reload();
      })
      .then((fn) => {
        unlistenModels = fn;
      });

    return () => {
      unlistenProg?.();
      unlistenGate?.();
      unlistenModels?.();
    };
  }, [reload]);

  const handleInstall = async (packId: string) => {
    setInstallingId(packId);
    setProgressPct(0);
    setVerifyingSha(false);
    setErrorMsg(null);
    try {
      await tauriClient.llmInstallAcceleratorPack(packId, defaultMirror);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    } finally {
      setInstallingId(null);
      setVerifyingSha(false);
    }
  };

  const handleRemove = async (packId: string) => {
    setErrorMsg(null);
    try {
      await tauriClient.llmRemoveAcceleratorPack(packId);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleVerifySpeedup = async (packId: string, modelId: string) => {
    setVerifyingGatePackId(packId);
    setErrorMsg(null);
    try {
      await tauriClient.llmVerifySpeculativeSpeedup(modelId, packId);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    } finally {
      setVerifyingGatePackId(null);
    }
  };

  const items = useMemo<NormalizedAcceleratorItem[]>(() => {
    return storePacks.map((pack) => {
      const compatibleModels = storeModels.filter((m) => matchesDenseTarget(pack, m));
      const pickedId =
        selectedTargetByPack[pack.id] &&
        compatibleModels.some((m) => m.id === selectedTargetByPack[pack.id])
          ? selectedTargetByPack[pack.id]
          : compatibleModels[0]?.id;
      const pickedModel = compatibleModels.find((m) => m.id === pickedId);
      const verdict =
        (pickedModel
          ? storeVerdicts.find((v) => v.targetModelId === pickedModel.id)
          : undefined) ?? storeVerdicts.find((v) => v.packId === pack.id);

      const selectorSlot =
        pack.installed && compatibleModels.length > 1 && pickedModel ? (
          <SelectPopover
            value={pickedModel.id}
            options={compatibleModels.map((m) => ({
              value: m.id,
              label: m.displayName,
            }))}
            ariaLabel={t("models.colModel")}
            triggerLabel={pickedModel.displayName}
            triggerClassName="max-w-[200px] text-xs"
            menuWidthClass="w-64"
            onChange={(val) =>
              setSelectedTargetByPack((prev) => ({ ...prev, [pack.id]: val }))
            }
          />
        ) : null;

      return {
        id: pack.id,
        displayName: pack.displayName,
        trustTier: pack.trustTier,
        speedupHint: pack.speedupHint,
        sizeBytes: pack.sizeBytes,
        publisher: pack.publisher,
        targetLabel: `${pack.targetFamily} (${pack.targetMinParamsLabel})`,
        metaLabel: t("llmAccelerators.meta", { nMax: pack.recommendedDraftNMax }),
        extraMetaLabel: t("llmAccelerators.moeNote"),
        installed: pack.installed,
        verdict: verdict ?? null,
        verifyingGate: verifyingGatePackId === pack.id,
        canVerifyGate: Boolean(pickedModel),
        targetSelectorSlot: selectorSlot,
        onVerifyGate: pickedModel
          ? () => void handleVerifySpeedup(pack.id, pickedModel.id)
          : undefined,
      };
    });
  }, [
    storePacks,
    storeModels,
    storeVerdicts,
    selectedTargetByPack,
    verifyingGatePackId,
    t,
  ]);

  if (items.length === 0) return null;

  return (
    <div className="space-y-2">
      {errorMsg && (
        <div className="rounded-xl border border-red-500/30 bg-red-500/10 px-4 py-2.5 text-xs text-red-700 dark:text-red-300">
          {errorMsg}
        </div>
      )}
      <UnifiedAcceleratorPacksCard
        title={t("llmAccelerators.title")}
        subtitle={t("llmAccelerators.subtitle")}
        extraHeaderBadge={t("llmAccelerators.gateBadge")}
        items={items}
        installingPackId={installingId}
        installProgressPercent={progressPct}
        isVerifyingSha256={verifyingSha}
        onInstall={(id) => void handleInstall(id)}
        onRemove={(id) => void handleRemove(id)}
      />
    </div>
  );
}
