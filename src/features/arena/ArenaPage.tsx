import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Info,
  Play,
  Plus,
  Scale,
  Square,
  Trash2,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { SelectPopover } from "@/core/components/SelectPopover";
import { formatBytes } from "@/core/components/format";
import type { ThinkingBudget } from "@/core/types/ipc";
import { ArenaComparisonBoard } from "./ArenaComparisonBoard";
import { ScorecardModal } from "./ScorecardModal";
import { useArenaStore } from "./useArenaStore";

interface ArenaPageProps {
  sidebarOpen: boolean;
  onOpenModels: () => void;
}

const MAX_TOKEN_OPTIONS = [
  { value: "256", label: "256" },
  { value: "512", label: "512" },
  { value: "1024", label: "1024" },
  { value: "2048", label: "2048" },
];

const TEMP_OPTIONS = [
  { value: "0", label: "0.0" },
  { value: "0.2", label: "0.2" },
  { value: "0.7", label: "0.7" },
];

export function ArenaPage({ sidebarOpen, onOpenModels }: ArenaPageProps) {
  const { t } = useTranslation();
  const [showSystemPrompt, setShowSystemPrompt] = useState(false);

  const {
    presets,
    models,
    runs,
    activeRunId,
    selectedModelIds,
    prompt,
    systemPrompt,
    maxTokens,
    temperature,
    thinkingBudget,
    runningRunId,
    scorecardBundle,
    scorecardOpen,
    error,
    hydrate,
    initListeners,
    setPrompt,
    setSystemPrompt,
    setMaxTokens,
    setTemperature,
    setThinkingBudget,
    toggleModelId,
    selectRun,
    startRun,
    cancelRun,
    setWinner,
    deleteRun,
    openScorecard,
    closeScorecard,
    clearError,
  } = useArenaStore();

  useEffect(() => {
    void hydrate();
    let cleanup: (() => void) | undefined;
    void initListeners().then((fn) => {
      cleanup = fn;
    });
    return () => cleanup?.();
  }, [hydrate, initListeners]);

  const activeRun = runs.find((r) => r.id === activeRunId) ?? null;
  const isRunning = runningRunId !== null;

  return (
    <div className="flex h-full min-h-0 overflow-hidden">
      {sidebarOpen && (
        <aside className="flex w-[240px] shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-surface)]">
          <div className="p-3">
            <Button
              variant="primary"
              size="sm"
              className="w-full justify-center"
              onClick={() => selectRun(null)}
            >
              <Plus className="h-3.5 w-3.5" />
              {t("arena.newRun")}
            </Button>
          </div>
          <div className="px-3 pb-1.5 text-[11px] font-medium text-[var(--text-muted)]">
            {t("arena.historyTitle")}
          </div>
          <div className="flex-1 space-y-1 overflow-y-auto px-2 pb-3">
            {runs.length === 0 ? (
              <p className="px-2 py-6 text-center text-xs text-[var(--text-muted)]">
                {t("arena.emptyHistory")}
              </p>
            ) : (
              runs.map((run) => {
                const selected = run.id === activeRunId;
                const best = run.entries.reduce(
                  (acc, e) => Math.max(acc, e.decodeTokensPerSec ?? 0),
                  0,
                );
                return (
                  <div
                    key={run.id}
                    className={`group flex items-start gap-2 rounded-xl border px-2.5 py-2 text-left transition cursor-pointer ${
                      selected
                        ? "border-[var(--accent)]/40 bg-[var(--accent)]/8"
                        : "border-transparent hover:bg-[var(--bg-muted)]"
                    }`}
                    onClick={() => selectRun(run.id)}
                  >
                    <Scale className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-xs font-medium text-[var(--text-primary)]">
                        {run.prompt}
                      </p>
                      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[10px] text-[var(--text-muted)]">
                        <span>{t("arena.modelsCount", { count: run.entries.length })}</span>
                        {best > 0 && (
                          <span className="font-mono text-[var(--accent-emerald)]">
                            {t("arena.fastestBadge", { speed: best.toFixed(1) })}
                          </span>
                        )}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void deleteRun(run.id);
                      }}
                      disabled={runningRunId === run.id}
                      aria-label={t("arena.deleteRun")}
                      className="rounded p-0.5 text-[var(--text-muted)] opacity-0 transition hover:text-[var(--accent-red)] group-hover:opacity-100 cursor-pointer disabled:opacity-30"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </aside>
      )}

      <main className="min-w-0 flex-1 overflow-y-auto p-5">
        <div className="mx-auto max-w-6xl space-y-4">
          <div className="flex flex-wrap items-end justify-between gap-3">
            <div>
              <h1 className="text-lg font-semibold tracking-tight text-[var(--text-primary)]">
                {t("arena.title")}
              </h1>
              <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
                {t("arena.subtitle")}
              </p>
            </div>
            {isRunning && (
              <Button variant="danger" size="sm" onClick={() => void cancelRun()}>
                <Square className="h-3.5 w-3.5" />
                {t("arena.cancelRun")}
              </Button>
            )}
          </div>

          {error && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-red-500/30 bg-red-500/8 px-3.5 py-2 text-xs text-[var(--accent-red)]">
              <span>{error}</span>
              <button
                type="button"
                onClick={clearError}
                className="text-[11px] font-medium underline cursor-pointer"
              >
                {t("common.close")}
              </button>
            </div>
          )}

          {activeRun ? (
            <ArenaComparisonBoard
              run={activeRun}
              isRunning={runningRunId === activeRun.id}
              onSetWinner={(mid) => void setWinner(activeRun.id, mid)}
              onExportScorecard={() => void openScorecard(activeRun.id)}
              onDeleteRun={() => void deleteRun(activeRun.id)}
              onEditSetup={() => selectRun(null)}
            />
          ) : (
            <Card className="space-y-5">
              {/* Presets */}
              <div className="space-y-2">
                <span className="text-xs font-medium text-[var(--text-secondary)]">
                  {t("arena.presetsLabel")}
                </span>
                <div className="flex flex-wrap gap-2">
                  {presets.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => {
                        setPrompt(p.prompt);
                        setMaxTokens(p.recommendedMaxTokens);
                      }}
                      className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1 text-xs font-medium text-[var(--text-secondary)] transition hover:border-[var(--accent)]/50 hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      {t(`arena.preset.${p.category}`)}
                    </button>
                  ))}
                </div>
              </div>

              {/* Prompt */}
              <div className="space-y-1.5">
                <label className="text-xs font-medium text-[var(--text-secondary)]">
                  {t("arena.promptLabel")}
                </label>
                <textarea
                  value={prompt}
                  onChange={(e) => setPrompt(e.target.value)}
                  rows={4}
                  placeholder={t("arena.promptPlaceholder")}
                  className="w-full resize-y rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2.5 text-sm text-[var(--text-primary)] outline-none transition focus:border-[var(--accent)]"
                />
                <button
                  type="button"
                  onClick={() => setShowSystemPrompt((v) => !v)}
                  className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)] transition hover:text-[var(--text-primary)] cursor-pointer"
                >
                  {showSystemPrompt ? (
                    <ChevronDown className="h-3.5 w-3.5" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5" />
                  )}
                  {t("arena.systemPromptToggle")}
                </button>
                {showSystemPrompt && (
                  <textarea
                    value={systemPrompt}
                    onChange={(e) => setSystemPrompt(e.target.value)}
                    rows={2}
                    placeholder={t("arena.systemPromptPlaceholder")}
                    className="w-full resize-y rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs text-[var(--text-primary)] outline-none transition focus:border-[var(--accent)]"
                  />
                )}
              </div>

              {/* Model picker */}
              <div className="space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-[var(--text-secondary)]">
                    {t("arena.modelsLabel")}
                  </span>
                  <span className="font-mono text-[11px] text-[var(--text-muted)]">
                    {selectedModelIds.length} / 6
                  </span>
                </div>
                {models.length === 0 ? (
                  <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 px-4 py-5 text-xs text-[var(--text-muted)]">
                    <span>{t("arena.modelsEmpty")}</span>
                    <Button variant="secondary" size="sm" onClick={onOpenModels}>
                      {t("arena.goToModels")}
                    </Button>
                  </div>
                ) : (
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
                    {models.map((m) => {
                      const orderIdx = selectedModelIds.indexOf(m.id);
                      const checked = orderIdx !== -1;
                      const quant = m.quantLabel ?? m.metadata?.quantLabel ?? "GGUF";
                      return (
                        <button
                          key={m.id}
                          type="button"
                          onClick={() => toggleModelId(m.id)}
                          className={`flex items-start gap-2.5 rounded-xl border p-3 text-left transition cursor-pointer ${
                            checked
                              ? "border-[var(--accent)] bg-[var(--accent)]/8"
                              : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          <span
                            className={`mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full border text-[10px] font-semibold ${
                              checked
                                ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--on-cta)]"
                                : "border-[var(--border-strong)] text-transparent"
                            }`}
                          >
                            {checked ? orderIdx + 1 : <Check className="h-3 w-3" />}
                          </span>
                          <div className="min-w-0 flex-1">
                            <div className="truncate text-xs font-semibold text-[var(--text-primary)]">
                              {m.displayName}
                            </div>
                            <div className="mt-1 flex flex-wrap items-center gap-1.5">
                              <Badge className="font-mono text-[10px]">{quant}</Badge>
                              <span className="font-mono text-[10px] text-[var(--text-muted)]">
                                {formatBytes(m.fileSizeBytes)}
                              </span>
                            </div>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* Run controls */}
              <div className="flex flex-wrap items-end justify-between gap-4 border-t border-[var(--border-subtle)] pt-4">
                <div className="flex flex-wrap items-end gap-4">
                  <div className="space-y-1">
                    <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                      {t("arena.maxTokens")}
                    </span>
                    <SelectPopover
                      variant="field"
                      value={String(maxTokens)}
                      onChange={(val) => setMaxTokens(Number(val))}
                      options={MAX_TOKEN_OPTIONS}
                    />
                  </div>
                  <div className="space-y-1">
                    <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                      {t("arena.temperature")}
                    </span>
                    <SelectPopover
                      variant="field"
                      value={String(temperature)}
                      onChange={(val) => setTemperature(Number(val))}
                      options={TEMP_OPTIONS}
                    />
                  </div>
                  <div className="space-y-1">
                    <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                      {t("arena.thinking")}
                    </span>
                    <SegmentedControl<ThinkingBudget>
                      value={thinkingBudget}
                      onChange={setThinkingBudget}
                      options={[
                        { value: "auto", label: t("arena.thinkingOpt.auto") },
                        { value: "off", label: t("arena.thinkingOpt.off") },
                        { value: "concise", label: t("arena.thinkingOpt.concise") },
                        { value: "deep", label: t("arena.thinkingOpt.deep") },
                      ]}
                    />
                  </div>
                </div>

                <Button
                  variant="primary"
                  size="md"
                  disabled={isRunning || !prompt.trim() || selectedModelIds.length === 0}
                  onClick={() => void startRun()}
                >
                  <Play className="h-4 w-4" />
                  {t("arena.startRun")}
                </Button>
              </div>

              <div className="flex items-start gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/45 px-3 py-2 text-[11px] text-[var(--text-muted)]">
                <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span>{t("arena.serialHint")}</span>
              </div>
            </Card>
          )}
        </div>
      </main>

      <ScorecardModal open={scorecardOpen} bundle={scorecardBundle} onClose={closeScorecard} />
    </div>
  );
}
