import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Save } from "lucide-react";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { SelectPopover } from "@/core/components/SelectPopover";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { DualBrainConfig, DualBrainMode, ModelRecord } from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";

export function DualBrainSettingsCard() {
  const { t } = useTranslation();
  const [dualBrain, setDualBrain] = useState<DualBrainConfig>({
    enabled: false,
    fastModelId: null,
    deepModelId: null,
    routingMode: "auto",
  });
  const [localModels, setLocalModels] = useState<ModelRecord[]>([]);
  const [savedDualBrain, setSavedDualBrain] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void Promise.all([
      tauriClient.getDualBrainConfig().catch(() => null),
      tauriClient.listModels().catch(() => [] as ModelRecord[]),
    ]).then(([cfg, mods]) => {
      if (cfg) setDualBrain(cfg);
      setLocalModels(mods);
    });
  }, []);

  return (
    <Card className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold">{t("settings.dualBrainTitle")}</h3>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t("settings.dualBrainDesc")}</p>
        </div>
        <label className="inline-flex items-center gap-2 text-xs cursor-pointer">
          <input
            type="checkbox"
            checked={dualBrain.enabled}
            onChange={(e) => setDualBrain((prev) => ({ ...prev, enabled: e.target.checked }))}
            className="accent-[var(--accent)]"
          />
          <span>{dualBrain.enabled ? t("common.active") : t("planner.speculativeOff")}</span>
        </label>
      </div>

      <div className="grid gap-3 sm:grid-cols-3 text-xs">
        <div className="space-y-1">
          <span className="block text-[var(--text-muted)]">{t("settings.dualBrainFast")}</span>
          <SelectPopover
            variant="field"
            value={dualBrain.fastModelId ?? ""}
            ariaLabel={t("settings.dualBrainFast")}
            onChange={(val) => setDualBrain((prev) => ({ ...prev, fastModelId: val || null }))}
            options={[
              { value: "", label: t("settings.dualBrainAutoPick") },
              ...localModels.map((m) => ({ value: m.id, label: m.displayName })),
            ]}
          />
        </div>
        <div className="space-y-1">
          <span className="block text-[var(--text-muted)]">{t("settings.dualBrainDeep")}</span>
          <SelectPopover
            variant="field"
            value={dualBrain.deepModelId ?? ""}
            ariaLabel={t("settings.dualBrainDeep")}
            onChange={(val) => setDualBrain((prev) => ({ ...prev, deepModelId: val || null }))}
            options={[
              { value: "", label: t("settings.dualBrainAutoPick") },
              ...localModels.map((m) => ({ value: m.id, label: m.displayName })),
            ]}
          />
        </div>
        <div className="space-y-1">
          <span className="block text-[var(--text-muted)]">{t("settings.dualBrainMode")}</span>
          <SelectPopover
            variant="field"
            value={dualBrain.routingMode}
            ariaLabel={t("settings.dualBrainMode")}
            onChange={(val) =>
              setDualBrain((prev) => ({ ...prev, routingMode: val as DualBrainMode }))
            }
            options={[
              { value: "auto", label: t("chat.brainAuto") },
              { value: "manual", label: t("chat.brainManual") },
            ]}
          />
        </div>
      </div>

      <div className="flex justify-end">
        <Button
          variant="primary"
          size="sm"
          onClick={() => {
            if (!isTauriRuntime()) {
              setSavedDualBrain(true);
              window.setTimeout(() => setSavedDualBrain(false), 1500);
              return;
            }
            void tauriClient.setDualBrainConfig(dualBrain).then(() => {
              setSavedDualBrain(true);
              window.setTimeout(() => setSavedDualBrain(false), 1500);
            });
          }}
        >
          <Save className="h-3.5 w-3.5" />
          {savedDualBrain ? t("common.saved") : t("common.save")}
        </Button>
      </div>
    </Card>
  );
}
