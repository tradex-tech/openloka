import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp } from "lucide-react";
import { CopyButton } from "@/core/components/CopyButton";
import { SelectPopover } from "@/core/components/SelectPopover";
import { formatCliCommand } from "@/core/components/format";
import type {
  BackendKind,
  DraftPairCandidate,
  KvCacheType,
  LaunchPlan,
  PlanOverrides,
} from "@/core/types/ipc";

interface ExpertDrawerProps {
  open: boolean;
  onToggle: () => void;
  plan: LaunchPlan;
  overrides: PlanOverrides;
  drafters?: DraftPairCandidate[];
  onChangeOverrides: (next: PlanOverrides) => void;
}

export function ExpertDrawer({
  open,
  onToggle,
  plan,
  overrides,
  drafters = [],
  onChangeOverrides,
}: ExpertDrawerProps) {
  const { t } = useTranslation();
  const cliCommand = formatCliCommand(plan.cliArgs);

  const patch = (partial: Partial<PlanOverrides>) => {
    onChangeOverrides({ ...overrides, ...partial });
  };

  return (
    <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
      <button
        type="button"
        onClick={onToggle}
        className="flex w-full items-center justify-between px-3.5 py-2.5 text-xs font-medium text-[var(--text-secondary)] transition hover:text-[var(--text-primary)] cursor-pointer"
      >
        <span>{t("planner.expertDrawer")}</span>
        {open ? <ChevronUp className="h-4 w-4" /> : <ChevronDown className="h-4 w-4" />}
      </button>

      {open && (
        <div className="space-y-4 border-t border-[var(--border-subtle)] p-4 text-xs">
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <span className="block text-[var(--text-muted)]">{t("planner.backend")}</span>
              <SelectPopover
                variant="field"
                value={overrides.backend ?? plan.backend}
                ariaLabel={t("planner.backend")}
                triggerClassName="rounded-lg bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                onChange={(val) => patch({ backend: val as BackendKind })}
                options={[
                  { value: "vulkan", label: "Vulkan" },
                  { value: "cuda", label: "CUDA" },
                  { value: "cpu", label: "CPU" },
                ]}
              />
            </div>

            <div className="space-y-1">
              <span className="block text-[var(--text-muted)]">{t("planner.contextLength")}</span>
              <SelectPopover
                variant="field"
                value={String(overrides.contextLength ?? plan.contextLength)}
                ariaLabel={t("planner.contextLength")}
                triggerClassName="rounded-lg bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs tabular-nums"
                onChange={(val) => patch({ contextLength: Number(val) })}
                options={[2048, 4096, 8192, 16384, 32768].map((ctx) => ({
                  value: String(ctx),
                  label: String(ctx),
                }))}
              />
            </div>

            <div className="space-y-1">
              <span className="block text-[var(--text-muted)]">{t("planner.kvType")}</span>
              <SelectPopover
                variant="field"
                value={overrides.kvCacheType ?? plan.kvCacheType}
                ariaLabel={t("planner.kvType")}
                triggerClassName="rounded-lg bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                onChange={(val) => patch({ kvCacheType: val as KvCacheType })}
                options={[
                  { value: "f16", label: "f16" },
                  { value: "q8_0", label: "q8_0" },
                  { value: "iq4_nl", label: "iq4_nl" },
                  { value: "q4_0", label: "q4_0" },
                ]}
              />
            </div>

            <label className="space-y-1">
              <span className="text-[var(--text-muted)]">{t("planner.gpuLayers")}</span>
              <input
                type="number"
                min={0}
                max={999}
                value={overrides.gpuLayers ?? plan.gpuLayers}
                onChange={(e) => patch({ gpuLayers: Math.max(0, Number(e.target.value) || 0) })}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 tabular-nums"
              />
            </label>

            <label className="space-y-1">
              <span className="text-[var(--text-muted)]">{t("planner.nCpuMoe")}</span>
              <input
                type="number"
                min={0}
                max={200}
                value={overrides.nCpuMoe ?? plan.nCpuMoe ?? 0}
                onChange={(e) => {
                  const val = Number(e.target.value) || 0;
                  patch({ nCpuMoe: val > 0 ? val : null, cpuMoeAll: false });
                }}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 tabular-nums"
              />
            </label>

            <label className="space-y-1">
              <span className="text-[var(--text-muted)]">{t("planner.threads")}</span>
              <input
                type="number"
                min={1}
                max={128}
                value={overrides.threads ?? plan.threads}
                onChange={(e) => patch({ threads: Math.max(1, Number(e.target.value) || 1) })}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 tabular-nums"
              />
            </label>

            <label className="space-y-1">
              <span className="text-[var(--text-muted)]">{t("planner.threadsBatch")}</span>
              <input
                type="number"
                min={1}
                max={256}
                value={overrides.threadsBatch ?? plan.threadsBatch}
                onChange={(e) =>
                  patch({ threadsBatch: Math.max(1, Number(e.target.value) || 1) })
                }
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 tabular-nums"
              />
            </label>

            <label className="space-y-1">
              <span className="text-[var(--text-muted)]">{t("planner.batchSize")}</span>
              <input
                type="number"
                min={64}
                max={8192}
                step={64}
                value={overrides.batchSize ?? plan.batchSize}
                onChange={(e) =>
                  patch({ batchSize: Math.max(64, Number(e.target.value) || 512) })
                }
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 tabular-nums"
              />
            </label>

            <label className="space-y-1">
              <span className="text-[var(--text-muted)]">{t("planner.ubatchSize")}</span>
              <input
                type="number"
                min={32}
                max={4096}
                step={32}
                value={overrides.ubatchSize ?? plan.ubatchSize}
                onChange={(e) =>
                  patch({ ubatchSize: Math.max(32, Number(e.target.value) || 256) })
                }
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 tabular-nums"
              />
            </label>

            <div className="space-y-1">
              <span className="block text-[var(--text-muted)]">{t("planner.speculativeLabel")}</span>
              <SelectPopover
                variant="field"
                value={
                  overrides.specType === "none"
                    ? "none"
                    : (overrides.draftModelPath ?? "auto")
                }
                ariaLabel={t("planner.speculativeLabel")}
                triggerClassName="rounded-lg bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                onChange={(val) => {
                  if (val === "none") {
                    patch({ specType: "none", draftModelPath: null });
                  } else if (val === "auto") {
                    const next = { ...overrides };
                    delete next.specType;
                    delete next.draftModelPath;
                    delete next.specDraftNMax;
                    onChangeOverrides(next);
                  } else {
                    const chosen = drafters.find((d) => d.path === val);
                    patch({
                      draftModelPath: val,
                      specType: chosen?.method.replace("_", "-") ?? "draft-simple",
                      specDraftNMax: chosen?.suggestedDraftNMax ?? 6,
                    });
                  }
                }}
                options={[
                  { value: "auto", label: t("planner.speculativeAuto") },
                  { value: "none", label: t("planner.speculativeOff") },
                  ...drafters.map((d) => ({
                    value: d.path,
                    label: `${d.method.replace("draft_", "").toUpperCase()} · ${d.displayName}`,
                  })),
                ]}
              />
            </div>
          </div>

          <div className="flex flex-wrap gap-5">
            <label className="inline-flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={overrides.flashAttention ?? plan.flashAttention}
                onChange={(e) => patch({ flashAttention: e.target.checked })}
                className="accent-[var(--accent)]"
              />
              <span>{t("planner.flashAttn")}</span>
            </label>
            <label className="inline-flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={overrides.cpuMoeAll ?? plan.cpuMoeAll}
                onChange={(e) => patch({ cpuMoeAll: e.target.checked })}
                className="accent-[var(--accent)]"
              />
              <span>{t("planner.cpuMoeAll")}</span>
            </label>
          </div>

          <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
            <div className="mb-1.5 flex items-center justify-between gap-2">
              <span className="text-[11px] font-medium text-[var(--text-muted)]">
                {t("planner.cliArgs")}
              </span>
              <CopyButton text={cliCommand} />
            </div>
            <pre className="overflow-x-auto whitespace-pre-wrap break-all font-mono text-[11px] text-[var(--text-primary)]">
              {cliCommand}
            </pre>
          </div>
        </div>
      )}
    </div>
  );
}
