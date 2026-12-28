import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Plus, ShieldCheck, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { SecuritySettings } from "@/core/types/ipc";

export function SecuritySettingsCard() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<SecuritySettings | null>(null);
  const [draftOrg, setDraftOrg] = useState("");
  const [savedNotice, setSavedNotice] = useState(false);

  useEffect(() => {
    let alive = true;
    void tauriClient
      .getSecuritySettings()
      .then((res) => {
        if (alive) setSettings(res);
      })
      .catch(() => {
        if (alive) {
          setSettings({
            blockHighRisk: true,
            trustedPublishers: [],
            builtInPublishers: ["qwen", "google", "unsloth", "bartowski", "ggml-org"],
          });
        }
      });
    return () => {
      alive = false;
    };
  }, []);

  const persist = async (nextBlock: boolean, nextTrusted: string[]) => {
    const updated = await tauriClient.setSecuritySettings(nextBlock, nextTrusted);
    setSettings(updated);
    setSavedNotice(true);
    window.setTimeout(() => setSavedNotice(false), 1200);
  };

  const handleAddOrg = () => {
    if (!settings) return;
    const cleaned = draftOrg.trim().toLowerCase();
    if (!cleaned || settings.trustedPublishers.includes(cleaned)) {
      setDraftOrg("");
      return;
    }
    setDraftOrg("");
    void persist(settings.blockHighRisk, [...settings.trustedPublishers, cleaned]);
  };

  const handleRemoveOrg = (org: string) => {
    if (!settings) return;
    void persist(
      settings.blockHighRisk,
      settings.trustedPublishers.filter((o) => o !== org),
    );
  };

  if (!settings) return null;

  return (
    <Card className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ShieldCheck className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-semibold">{t("security.settingsTitle")}</h3>
        </div>
        {savedNotice && (
          <Badge className="border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300">
            {t("common.saved")}
          </Badge>
        )}
      </div>

      <p className="text-xs text-[var(--text-muted)]">{t("security.settingsDesc")}</p>

      <label className="flex items-start gap-2.5 text-xs cursor-pointer">
        <input
          type="checkbox"
          checked={settings.blockHighRisk}
          onChange={(e) => void persist(e.target.checked, settings.trustedPublishers)}
          className="mt-0.5 accent-[var(--accent)]"
        />
        <div>
          <div className="font-medium text-[var(--text-primary)]">
            {t("security.blockHighRiskLabel")}
          </div>
          <p className="mt-0.5 text-[var(--text-muted)]">{t("security.blockHighRiskDesc")}</p>
        </div>
      </label>

      <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3 text-xs">
        <div className="font-medium text-[var(--text-primary)]">
          {t("security.customTrustedTitle")}
        </div>
        <div className="flex gap-2">
          <input
            type="text"
            value={draftOrg}
            onChange={(e) => setDraftOrg(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleAddOrg();
            }}
            placeholder={t("security.customTrustedPlaceholder")}
            className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-1.5 font-mono text-xs outline-none focus:border-[var(--accent)]"
          />
          <Button size="sm" onClick={handleAddOrg}>
            <Plus className="h-3.5 w-3.5" />
            {t("common.add")}
          </Button>
        </div>
        {settings.trustedPublishers.length > 0 && (
          <div className="flex flex-wrap gap-1.5 pt-1">
            {settings.trustedPublishers.map((org) => (
              <Badge key={org} className="inline-flex items-center gap-1 font-mono">
                <span>{org}</span>
                <button
                  type="button"
                  onClick={() => handleRemoveOrg(org)}
                  aria-label={org}
                  className="text-[var(--text-muted)] hover:text-red-500 cursor-pointer"
                >
                  <X className="h-3 w-3" />
                </button>
              </Badge>
            ))}
          </div>
        )}
      </div>

      <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3 text-xs">
        <div className="text-[var(--text-muted)]">{t("security.builtInTrustedTitle")}</div>
        <div className="flex flex-wrap gap-1.5">
          {settings.builtInPublishers.map((org) => (
            <Badge
              key={org}
              className="border-emerald-500/20 bg-emerald-500/5 font-mono text-[10px] text-[var(--text-secondary)]"
            >
              {org}
            </Badge>
          ))}
        </div>
      </div>
    </Card>
  );
}
