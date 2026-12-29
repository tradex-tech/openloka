import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { ExternalLink, FolderOpen, KeyRound, Save, ShieldCheck } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { OpenLokaLogo } from "@/core/components/OpenLokaLogo";
import { APP_VERSION } from "@/core/version";
import { SelectPopover } from "@/core/components/SelectPopover";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { DualBrainConfig, DualBrainMode, MirrorId, ModelRecord } from "@/core/types/ipc";
import { McpSettingsCard } from "@/features/mcp/McpSettingsCard";
import { SecuritySettingsCard } from "@/features/settings/SecuritySettingsCard";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { useAppStore, type LanguageSetting, type ThemeMode } from "./useAppStore";

export function SettingsPage() {
  const { t } = useTranslation();
  const {
    theme,
    language,
    defaultMirror,
    downloadConcurrency,
    managedModelsDir,
    studioRoot,
    studioAutoUnloadLlm,
    studioIdleUnloadMinutes,
    minimizeToTray,
    hfTokenSet,
    setTheme,
    setLanguage,
    setDefaultMirror,
    setDownloadConcurrency,
    setManagedModelsDir,
    setStudioRoot,
    setStudioAutoUnloadLlm,
    setStudioIdleUnloadMinutes,
    setMinimizeToTray,
    setHfToken,
  } = useAppStore();

  const [dirDraft, setDirDraft] = useState(managedModelsDir);
  const [savedDir, setSavedDir] = useState(false);
  const [studioDirDraft, setStudioDirDraft] = useState(studioRoot);
  const [savedStudioDir, setSavedStudioDir] = useState(false);
  const [tokenDraft, setTokenDraft] = useState("");
  const [savedToken, setSavedToken] = useState(false);

  const [dualBrain, setDualBrain] = useState<DualBrainConfig>({
    enabled: false,
    fastModelId: null,
    deepModelId: null,
    routingMode: "auto",
  });
  const [localModels, setLocalModels] = useState<ModelRecord[]>([]);
  const [savedDualBrain, setSavedDualBrain] = useState(false);
  const [startupPrewarm, setStartupPrewarm] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void Promise.all([
      tauriClient.getDualBrainConfig().catch(() => null),
      tauriClient.listModels().catch(() => [] as ModelRecord[]),
      tauriClient.getAllSettings().catch(() => ({}) as Record<string, unknown>),
    ]).then(([cfg, mods, allSettings]) => {
      if (cfg) setDualBrain(cfg);
      setLocalModels(mods);
      setStartupPrewarm(allSettings.startup_prewarm_last_model === true);
    });
  }, []);

  useEffect(() => {
    setDirDraft(managedModelsDir);
  }, [managedModelsDir]);

  useEffect(() => {
    setStudioDirDraft(studioRoot);
  }, [studioRoot]);

  const handleBrowseDir = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false });
      if (typeof selected === "string" && selected.trim()) {
        setDirDraft(selected);
      }
    } catch {
      // cancelled
    }
  };

  const handleSaveDir = async () => {
    await setManagedModelsDir(dirDraft.trim());
    setSavedDir(true);
    window.setTimeout(() => setSavedDir(false), 1500);
  };

  const handleBrowseStudioDir = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false });
      if (typeof selected === "string" && selected.trim()) {
        setStudioDirDraft(selected);
      }
    } catch {
      // cancelled
    }
  };

  const handleSaveStudioDir = async () => {
    await setStudioRoot(studioDirDraft.trim());
    setSavedStudioDir(true);
    window.setTimeout(() => setSavedStudioDir(false), 1500);
  };

  const handleSaveToken = async () => {
    await setHfToken(tokenDraft);
    setTokenDraft("");
    setSavedToken(true);
    window.setTimeout(() => setSavedToken(false), 1500);
  };

  return (
    <div className="mx-auto max-w-3xl space-y-5">
      <Card className="space-y-5">
        <h2 className="text-base font-semibold">{t("settings.title")}</h2>

        <div className="grid gap-4 sm:grid-cols-2">
          <div className="space-y-1.5 text-xs">
            <span className="block font-medium text-[var(--text-secondary)]">
              {t("settings.language")}
            </span>
            <SelectPopover
              variant="field"
              value={language}
              ariaLabel={t("settings.language")}
              onChange={(val) => void setLanguage(val as LanguageSetting)}
              options={[
                { value: "system", label: t("app.lang.system") },
                { value: "zh-TW", label: t("app.lang.zh-TW") },
                { value: "zh-CN", label: t("app.lang.zh-CN") },
                { value: "en-US", label: t("app.lang.en-US") },
              ]}
            />
          </div>

          <div className="space-y-1.5 text-xs">
            <span className="block font-medium text-[var(--text-secondary)]">
              {t("settings.theme")}
            </span>
            <SelectPopover
              variant="field"
              value={theme}
              ariaLabel={t("settings.theme")}
              onChange={(val) => void setTheme(val as ThemeMode)}
              options={[
                { value: "system", label: t("app.theme.system") },
                { value: "light", label: t("app.theme.light") },
                { value: "dark", label: t("app.theme.dark") },
              ]}
            />
          </div>
        </div>

        <div className="space-y-1.5">
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="space-y-1.5 text-xs">
              <span className="block font-medium text-[var(--text-secondary)]">
                {t("settings.defaultMirror")}
              </span>
              <SelectPopover
                variant="field"
                value={defaultMirror}
                ariaLabel={t("settings.defaultMirror")}
                onChange={(val) => void setDefaultMirror(val as MirrorId)}
                options={[
                  { value: "huggingface", label: "HuggingFace" },
                  { value: "hf-mirror", label: "hf-mirror" },
                  { value: "modelscope", label: "ModelScope" },
                ]}
              />
            </div>

            <div className="space-y-1.5 text-xs">
              <span className="block font-medium text-[var(--text-secondary)]">
                {t("settings.downloadConcurrency")}
              </span>
              <SelectPopover
                variant="field"
                value={String(downloadConcurrency)}
                ariaLabel={t("settings.downloadConcurrency")}
                onChange={(val) => void setDownloadConcurrency(Number(val))}
                options={[
                  { value: "1", label: t("settings.downloadConcurrency1") },
                  { value: "4", label: t("settings.downloadConcurrency4") },
                  { value: "8", label: t("settings.downloadConcurrency8") },
                  { value: "12", label: t("settings.downloadConcurrency12") },
                ]}
              />
            </div>
          </div>
          <p className="text-xs text-[var(--text-muted)]">
            {t("settings.downloadConcurrencyDesc")}
          </p>
        </div>

        <div className="space-y-1.5 text-xs">
          <span className="font-medium text-[var(--text-secondary)]">
            {t("settings.managedModelsDir")}
          </span>
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              value={dirDraft}
              onChange={(e) => setDirDraft(e.target.value)}
              placeholder={managedModelsDir || t("settings.defaultPathPlaceholder")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-xs"
            />
            <Button size="sm" onClick={() => void handleBrowseDir()}>
              <FolderOpen className="h-3.5 w-3.5" />
              {t("common.browse")}
            </Button>
            <Button variant="primary" size="sm" onClick={() => void handleSaveDir()}>
              <Save className="h-3.5 w-3.5" />
              {savedDir ? t("common.saved") : t("common.save")}
            </Button>
          </div>
        </div>

        <div className="space-y-1.5 text-xs">
          <span className="font-medium text-[var(--text-secondary)]">
            {t("settings.studioRoot")}
          </span>
          <p className="text-[var(--text-muted)]">{t("settings.studioRootDesc")}</p>
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              value={studioDirDraft}
              onChange={(e) => setStudioDirDraft(e.target.value)}
              placeholder={studioRoot || t("settings.defaultStudioPathPlaceholder")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-xs"
            />
            <Button size="sm" onClick={() => void handleBrowseStudioDir()}>
              <FolderOpen className="h-3.5 w-3.5" />
              {t("common.browse")}
            </Button>
            <Button variant="primary" size="sm" onClick={() => void handleSaveStudioDir()}>
              <Save className="h-3.5 w-3.5" />
              {savedStudioDir ? t("common.saved") : t("common.save")}
            </Button>
          </div>
        </div>

        <div className="space-y-3 border-t border-[var(--border-subtle)] pt-4">
          <label className="flex items-start gap-2.5 text-xs cursor-pointer">
            <input
              type="checkbox"
              checked={studioAutoUnloadLlm}
              onChange={(e) => void setStudioAutoUnloadLlm(e.target.checked)}
              className="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
            />
            <div>
              <div className="font-medium text-[var(--text-primary)]">
                {t("settings.studioAutoUnload")}
              </div>
              <div className="mt-0.5 text-[var(--text-muted)]">
                {t("settings.studioAutoUnloadDesc")}
              </div>
            </div>
          </label>

          <div className="space-y-1.5 text-xs">
            <span className="block font-medium text-[var(--text-primary)]">
              {t("settings.studioIdleUnload")}
            </span>
            <div className="sm:max-w-xs">
              <SelectPopover
                variant="field"
                value={String(studioIdleUnloadMinutes)}
                ariaLabel={t("settings.studioIdleUnload")}
                onChange={(val) => void setStudioIdleUnloadMinutes(Number(val))}
                triggerClassName="text-xs"
                options={[
                  { value: "0", label: t("settings.studioIdleImmediate") },
                  { value: "2", label: t("settings.studioIdleMinutes", { count: 2 }) },
                  { value: "5", label: t("settings.studioIdleMinutesRec", { count: 5 }) },
                  { value: "10", label: t("settings.studioIdleMinutes", { count: 10 }) },
                  { value: "-1", label: t("settings.studioIdleNever") },
                ]}
              />
            </div>
            <p className="text-[var(--text-muted)]">
              {t("settings.studioIdleUnloadDesc")}
            </p>
          </div>

          <label className="flex items-start gap-2.5 text-xs cursor-pointer">
            <input
              type="checkbox"
              checked={minimizeToTray}
              onChange={(e) => void setMinimizeToTray(e.target.checked)}
              className="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
            />
            <div>
              <div className="font-medium text-[var(--text-primary)]">
                {t("settings.minimizeToTray")}
              </div>
              <div className="mt-0.5 text-[var(--text-muted)]">
                {t("settings.minimizeToTrayDesc")}
              </div>
            </div>
          </label>

          <label className="flex items-start gap-2.5 text-xs cursor-pointer">
            <input
              type="checkbox"
              checked={startupPrewarm}
              onChange={(e) => {
                const next = e.target.checked;
                setStartupPrewarm(next);
                if (isTauriRuntime()) {
                  void tauriClient.setSetting("startup_prewarm_last_model", next).catch(() => {});
                }
              }}
              className="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
            />
            <div>
              <div className="font-medium text-[var(--text-primary)]">
                {t("settings.startupPrewarm")}
              </div>
              <div className="mt-0.5 text-[var(--text-muted)]">
                {t("settings.startupPrewarmDesc")}
              </div>
            </div>
          </label>
        </div>

        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-4 text-xs">
          <div className="flex items-center gap-2">
            <KeyRound className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span className="font-medium text-[var(--text-secondary)]">
              {t("settings.hfToken")}
            </span>
            {hfTokenSet && (
              <Badge className="border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300">
                {t("common.active")}
              </Badge>
            )}
          </div>
          <p className="text-[var(--text-muted)]">{t("settings.hfTokenDesc")}</p>
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="password"
              value={tokenDraft}
              onChange={(e) => setTokenDraft(e.target.value)}
              placeholder={t("settings.hfTokenPlaceholder")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-xs"
            />
            <Button variant="primary" size="sm" onClick={() => void handleSaveToken()}>
              <Save className="h-3.5 w-3.5" />
              {savedToken ? t("common.saved") : t("common.save")}
            </Button>
          </div>
        </div>
      </Card>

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
              onChange={(val) =>
                setDualBrain((prev) => ({ ...prev, fastModelId: val || null }))
              }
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
              onChange={(val) =>
                setDualBrain((prev) => ({ ...prev, deepModelId: val || null }))
              }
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

      <McpSettingsCard />

      <SecuritySettingsCard />

      <Card className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h3 className="text-sm font-semibold">{t("settings.logsTitle")}</h3>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t("settings.logsDesc")}</p>
        </div>
        <Button size="sm" onClick={() => void tauriClient.openLogsDir()}>
          <FolderOpen className="h-3.5 w-3.5" />
          {t("settings.openLogs")}
        </Button>
      </Card>

      <Card className="flex items-start gap-3 border-emerald-500/25 bg-emerald-500/6">
        <ShieldCheck className="mt-0.5 h-5 w-5 shrink-0 text-[var(--accent-emerald)]" />
        <div>
          <h3 className="text-sm font-semibold">{t("settings.privacyTitle")}</h3>
          <p className="mt-0.5 text-xs text-[var(--text-secondary)]">{t("settings.privacyDesc")}</p>
        </div>
      </Card>

      <Card className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <OpenLokaLogo className="h-10 w-10 shrink-0" />
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                  {t("settings.aboutTitle")}
                </h3>
                <Badge className="font-mono">v{APP_VERSION}</Badge>
                <Badge>Apache-2.0</Badge>
              </div>
              <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
                {t("settings.aboutPublisher")}
              </p>
            </div>
          </div>
        </div>

        <dl className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/45 text-xs">
          <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
            <dt className="text-[var(--text-muted)]">{t("settings.aboutWebsite")}</dt>
            <dd>
              <a
                href="https://www.tradex-tech.com/"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 font-medium text-[var(--accent)] hover:underline"
              >
                https://www.tradex-tech.com/
                <ExternalLink className="h-3 w-3" />
              </a>
            </dd>
          </div>
          <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
            <dt className="text-[var(--text-muted)]">{t("settings.aboutGithub")}</dt>
            <dd>
              <a
                href="https://github.com/tradex-tech/openloka"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 font-medium text-[var(--accent)] hover:underline"
              >
                github.com/tradex-tech/openloka
                <ExternalLink className="h-3 w-3" />
              </a>
            </dd>
          </div>
          <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
            <dt className="text-[var(--text-muted)]">{t("settings.aboutEmail")}</dt>
            <dd>
              <a
                href="mailto:service@tradex-tech.com"
                className="font-mono font-medium text-[var(--accent)] hover:underline"
              >
                service@tradex-tech.com
              </a>
            </dd>
          </div>
          <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
            <dt className="text-[var(--text-muted)]">{t("settings.aboutPhone")}</dt>
            <dd className="font-mono tabular-nums font-medium text-[var(--text-primary)]">
              +886-2-7742-0441 (02-7742-0441)
            </dd>
          </div>
          <div className="flex items-center justify-between gap-3 px-3.5 py-2.5">
            <dt className="text-[var(--text-muted)]">{t("settings.aboutLicense")}</dt>
            <dd className="font-medium text-[var(--text-primary)]">Apache License 2.0</dd>
          </div>
        </dl>

        <p className="text-[11px] text-[var(--text-muted)]">
          Copyright © 2026 Tradex CO., LTD. All rights reserved.
        </p>
      </Card>
    </div>
  );
}
