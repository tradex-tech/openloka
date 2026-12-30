import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FolderOpen, KeyRound, Save } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { PolicyManagedBadge } from "@/core/components/PolicyManagedBadge";
import { SelectPopover } from "@/core/components/SelectPopover";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { MirrorId } from "@/core/types/ipc";
import { McpSettingsCard } from "@/features/mcp/McpSettingsCard";
import { DualBrainSettingsCard } from "@/features/settings/DualBrainSettingsCard";
import { EnterpriseGovernanceCard } from "@/features/settings/EnterpriseGovernanceCard";
import { SecuritySettingsCard } from "@/features/settings/SecuritySettingsCard";
import { SettingsAboutCard } from "@/features/settings/SettingsAboutCard";
import { findPolicyLock, useRuntimeContextStore } from "@/features/settings/useRuntimeContextStore";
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
  const [startupPrewarm, setStartupPrewarm] = useState(false);
  const lockedKeys = useRuntimeContextStore((s) => s.context.lockedKeys);
  const allowRemoteDownloads = useRuntimeContextStore(
    (s) => s.context.effectivePolicy.allowRemoteDownloads,
  );
  const remoteDownloadLock = findPolicyLock(lockedKeys, "allowRemoteDownloads");

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void tauriClient
      .getAllSettings()
      .catch(() => ({}) as Record<string, unknown>)
      .then((allSettings) => {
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
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="font-medium text-[var(--text-secondary)]">
                  {t("settings.defaultMirror")}
                </span>
                {remoteDownloadLock && (
                  <PolicyManagedBadge source={remoteDownloadLock.source} />
                )}
              </div>
              <SelectPopover
                variant="field"
                value={defaultMirror}
                disabled={!allowRemoteDownloads}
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

      <DualBrainSettingsCard />

      <McpSettingsCard />

      <SecuritySettingsCard />

      <EnterpriseGovernanceCard />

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

      <SettingsAboutCard />
    </div>
  );
}
