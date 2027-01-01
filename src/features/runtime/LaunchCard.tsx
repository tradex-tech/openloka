import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, Play, RefreshCw, Square, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { MemoryTierBar } from "@/core/components/MemoryTierBar";
import { SelectPopover } from "@/core/components/SelectPopover";
import { ratingBadgeClass } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { DraftPairCandidate, ModelRecord } from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { ExpertDrawer } from "./ExpertDrawer";
import { useRuntimeStore } from "./useRuntimeStore";

interface LaunchCardProps {
  embedded?: boolean;
  onStarted?: () => void;
  onOpenModels?: () => void;
}

export function LaunchCard({ embedded = false, onStarted, onOpenModels }: LaunchCardProps) {
  const { t } = useTranslation();
  const [models, setModels] = useState<ModelRecord[]>([]);
  const [drafters, setDrafters] = useState<DraftPairCandidate[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);

  const {
    status,
    selectedModelId,
    overrides,
    previewPlan,
    loadingPlan,
    starting,
    engineBootstrapPercent,
    error,
    errorDetail,
    setSelectedModelId,
    setOverrides,
    startModel,
    stopModel,
  } = useRuntimeStore();

  const loadModels = useCallback(async () => {
    try {
      const list = await tauriClient.listModels();
      setModels(list);
      if (list.length > 0 && !useRuntimeStore.getState().selectedModelId) {
        setSelectedModelId(list[0].id);
      }
    } catch {
      // ignore outside Tauri
    }
  }, [setSelectedModelId]);

  useEffect(() => {
    void loadModels();
    let unlisten: (() => void) | undefined;
    void tauriClient
      .listen("hub://models-updated", () => {
        void loadModels();
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // ignore outside Tauri
      });
    return () => {
      unlisten?.();
    };
  }, [loadModels]);

  useEffect(() => {
    if (!selectedModelId || !isTauriRuntime()) {
      setDrafters([]);
      return;
    }
    let cancelled = false;
    void tauriClient
      .listCompatibleDrafters(selectedModelId)
      .then((items) => {
        if (!cancelled) setDrafters(items);
      })
      .catch(() => {
        if (!cancelled) setDrafters([]);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedModelId]);

  const isRunning = status.state === "running";
  const specDisabled = overrides.specType === "none";
  const activeDrafterPath = specDisabled
    ? null
    : (overrides.draftModelPath ?? previewPlan?.draftModelPath ?? null);
  const activeDrafter = drafters.find((d) => d.path === activeDrafterPath) ?? drafters[0] ?? null;
  const hasOverrides = Object.keys(overrides).some(
    (k) => overrides[k as keyof typeof overrides] !== undefined,
  );
  const switchingOrModified =
    isRunning &&
    Boolean(selectedModelId) &&
    (selectedModelId !== status.activeModelId || hasOverrides);

  const handleStart = async () => {
    const ok = await startModel();
    if (ok) onStarted?.();
  };

  const handleSwitchRestart = async () => {
    await stopModel();
    const ok = await startModel();
    if (ok) onStarted?.();
  };

  const body = (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2.5">
        {!embedded ? (
          <div className="flex items-center gap-2">
            <Zap className="h-4 w-4 text-[var(--accent)]" />
            <h3 className="text-sm font-semibold">{t("planner.title")}</h3>
            <Badge
              className={
                isRunning
                  ? "border-emerald-500/30 bg-emerald-500/12 text-[var(--accent-emerald)]"
                  : undefined
              }
            >
              {t(`planner.state.${status.state}`)}
            </Badge>
          </div>
        ) : (
          <Badge
            className={
              isRunning
                ? "border-emerald-500/30 bg-emerald-500/12 text-[var(--accent-emerald)]"
                : undefined
            }
          >
            {t(`planner.state.${status.state}`)}
          </Badge>
        )}

        <div className="flex flex-wrap items-center gap-2">
          {isRunning ? (
            <>
              {switchingOrModified && (
                <Button
                  variant="primary"
                  size="sm"
                  disabled={starting || loadingPlan}
                  onClick={() => void handleSwitchRestart()}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  {starting
                    ? engineBootstrapPercent !== null
                      ? t("planner.autoInstallingEngine", { percent: engineBootstrapPercent })
                      : t("planner.starting")
                    : t("planner.switchAndRestart")}
                </Button>
              )}
              <Button variant="danger" size="sm" onClick={() => void stopModel()}>
                <Square className="h-3.5 w-3.5" />
                {t("planner.stopModel")}
              </Button>
            </>
          ) : (
            <Button
              variant="primary"
              size="sm"
              disabled={!selectedModelId || starting || loadingPlan}
              onClick={() => void handleStart()}
            >
              <Play className="h-3.5 w-3.5" />
              {starting
                ? engineBootstrapPercent !== null
                  ? t("planner.autoInstallingEngine", { percent: engineBootstrapPercent })
                  : t("planner.starting")
                : t("planner.startModel")}
            </Button>
          )}
        </div>
      </div>

      {models.length === 0 ? (
        <div className="flex flex-col items-start gap-2.5 rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 p-4 text-sm text-[var(--text-muted)]">
          <p>{t("planner.noModels")}</p>
          {onOpenModels && (
            <Button size="sm" variant="primary" onClick={onOpenModels}>
              {t("chat.onboardingActionModel")}
            </Button>
          )}
        </div>
      ) : (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <SelectPopover
              variant="field"
              value={selectedModelId}
              ariaLabel={t("planner.selectModel")}
              className="min-w-0 flex-1"
              onChange={(val) => setSelectedModelId(val)}
              options={models.map((m) => ({
                value: m.id,
                label: m.quantLabel ? `${m.displayName} (${m.quantLabel})` : m.displayName,
              }))}
            />
            {previewPlan && (
              <div className="flex shrink-0 items-center gap-1.5">
                {previewPlan.mmprojPath && (
                  <Badge className="border-sky-500/30 bg-sky-500/12 text-sky-700 dark:text-sky-300">
                    {t("planner.visionBadge")}
                  </Badge>
                )}
                <Badge className={ratingBadgeClass(previewPlan.experienceRating)}>
                  {t(`planner.ratings.${previewPlan.experienceRating}`)}
                </Badge>
              </div>
            )}
          </div>

          {error && (
            <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
              <div>{t(`errors.${error}`, { defaultValue: error })}</div>
              {errorDetail && errorDetail !== t(`errors.${error}`, { defaultValue: error }) && (
                <div className="mt-1 break-words font-mono text-[11px] opacity-85">
                  {errorDetail}
                </div>
              )}
            </div>
          )}

          {previewPlan && (
            <>
              <MemoryTierBar plan={previewPlan} compact={embedded} />

              {previewPlan.warnings.length > 0 && (
                <div className="space-y-1.5">
                  {previewPlan.warnings.map((w) => (
                    <div
                      key={w}
                      className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-xs text-amber-800 dark:text-amber-200"
                    >
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                      <span>{t(`planner.warnings.${w}`, { defaultValue: w })}</span>
                    </div>
                  ))}
                </div>
              )}

              <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs">
                <div className="flex min-w-0 items-center gap-2">
                  <Zap className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                  <span className="font-medium text-[var(--text-primary)]">
                    {t("planner.speculativeLabel")}
                  </span>
                  {activeDrafter ? (
                    <Badge className="truncate border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                      {activeDrafter.method.replace("draft_", "").toUpperCase()} ·{" "}
                      {activeDrafter.displayName}
                    </Badge>
                  ) : (
                    <span className="truncate text-[var(--text-muted)]">
                      {t("planner.speculativeNoDrafter")}
                    </span>
                  )}
                </div>
                <label className="inline-flex shrink-0 items-center gap-1.5 cursor-pointer text-[var(--text-secondary)]">
                  <input
                    type="checkbox"
                    disabled={drafters.length === 0 && !activeDrafterPath}
                    checked={!specDisabled && Boolean(activeDrafterPath)}
                    onChange={(e) => {
                      if (e.target.checked) {
                        const next = { ...overrides };
                        delete next.specType;
                        delete next.draftModelPath;
                        delete next.specDraftNMax;
                        setOverrides(next);
                      } else {
                        setOverrides({
                          ...overrides,
                          specType: "none",
                          draftModelPath: null,
                        });
                      }
                    }}
                    className="accent-[var(--accent)]"
                  />
                  <span>{!specDisabled && activeDrafterPath ? t("common.active") : t("planner.speculativeOff")}</span>
                </label>
              </div>

              <ExpertDrawer
                open={drawerOpen}
                onToggle={() => setDrawerOpen((v) => !v)}
                plan={previewPlan}
                overrides={overrides}
                drafters={drafters}
                onChangeOverrides={setOverrides}
              />
            </>
          )}
        </div>
      )}
    </div>
  );

  if (embedded) return body;
  return <Card>{body}</Card>;
}
