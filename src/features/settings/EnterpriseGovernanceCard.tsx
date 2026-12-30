import { useState } from "react";
import { useTranslation } from "react-i18next";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Building2, CheckCircle2, Database, FileArchive, KeyRound, Lock, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { PolicyManagedBadge } from "@/core/components/PolicyManagedBadge";
import { tauriClient } from "@/core/ipc/tauriClient";
import { useRuntimeContextStore } from "./useRuntimeContextStore";

export function EnterpriseGovernanceCard() {
  const { t } = useTranslation();
  const { context, activating, activationError, activateLicense } = useRuntimeContextStore();
  const { entitlements, lockedKeys, knowledgeSources } = context;

  const [showActivateInput, setShowActivateInput] = useState(false);
  const [licenseDraft, setLicenseDraft] = useState("");
  const [activatedOk, setActivatedOk] = useState(false);
  const [exportingAudit, setExportingAudit] = useState(false);
  const [auditExportedOk, setAuditExportedOk] = useState(false);

  const sharedSources = knowledgeSources.filter((s) => s.kind !== "local_project");
  const isCommercial =
    entitlements.edition !== "community" ||
    lockedKeys.length > 0 ||
    sharedSources.length > 0;

  // Keep Community Settings clean and uncluttered unless enterprise policy/license is active
  // or the user explicitly expands offline license activation.
  if (!isCommercial && !showActivateInput) {
    return (
      <Card className="flex flex-wrap items-center justify-between gap-3 py-3.5">
        <div className="flex items-center gap-2.5 text-xs">
          <Building2 className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
          <div>
            <span className="font-medium text-[var(--text-primary)]">
              {t("governance.communityCardTitle")}
            </span>
            <span className="ml-2 text-[var(--text-muted)]">
              {t("governance.communityCardDesc")}
            </span>
          </div>
        </div>
        <Button size="sm" variant="ghost" onClick={() => setShowActivateInput(true)}>
          <KeyRound className="h-3.5 w-3.5" />
          {t("governance.importLicenseBtn")}
        </Button>
      </Card>
    );
  }

  const editionLabel =
    entitlements.edition === "enterprise"
      ? "Enterprise"
      : entitlements.edition === "oem"
        ? "OEM"
        : "Community";

  const renderLicenseStateBadge = () => {
    const st = entitlements.licenseState;
    switch (st.status) {
      case "valid":
        return (
          <Badge className="border-emerald-500/30 bg-emerald-500/12 text-emerald-700 dark:text-emerald-300">
            {t("governance.licenseValid")}
          </Badge>
        );
      case "grace_period":
        return (
          <Badge className="border-amber-500/35 bg-amber-500/12 text-amber-700 dark:text-amber-300">
            {t("governance.licenseGrace", { days: st.daysRemaining })}
          </Badge>
        );
      case "expired":
        return (
          <Badge className="border-amber-500/35 bg-amber-500/12 text-amber-700 dark:text-amber-300">
            {t("governance.licenseExpiredSoft")}
          </Badge>
        );
      case "invalid_signature":
      case "clock_skew_detected":
        return (
          <Badge className="border-red-500/30 bg-red-500/12 text-red-700 dark:text-red-300">
            {t("governance.licenseInvalid")}
          </Badge>
        );
      default:
        return <Badge>{editionLabel}</Badge>;
    }
  };

  const handleActivate = async () => {
    const ok = await activateLicense(licenseDraft.trim() || null);
    if (ok) {
      setActivatedOk(true);
      setLicenseDraft("");
      setShowActivateInput(false);
      window.setTimeout(() => setActivatedOk(false), 2000);
    }
  };

  const handleExportAuditZip = async () => {
    try {
      const selected = await saveDialog({
        defaultPath: "openloka-compliance-audit.zip",
        filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
      });
      if (typeof selected !== "string" || !selected.trim()) return;
      setExportingAudit(true);
      await tauriClient.exportComplianceAuditBundle(selected.trim());
      setAuditExportedOk(true);
      window.setTimeout(() => setAuditExportedOk(false), 2000);
    } catch {
      // cancelled or unsupported in community preview
    } finally {
      setExportingAudit(false);
    }
  };

  const canExportAudit =
    entitlements.complianceAuditEnabled || context.effectivePolicy.auditDetailLevel !== "off";

  return (
    <Card className="space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <Building2 className="h-4 w-4 text-[var(--accent)]" />
            <h3 className="text-sm font-semibold">{t("governance.title")}</h3>
            <Badge className="font-mono">{editionLabel}</Badge>
            {renderLicenseStateBadge()}
          </div>
          <p className="text-xs text-[var(--text-muted)]">
            {entitlements.licensedTo
              ? t("governance.licensedToDesc", {
                  org: entitlements.licensedTo,
                  seats: entitlements.maxSeats ?? "—",
                })
              : t("governance.policyActiveDesc")}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {canExportAudit && (
            <Button
              size="sm"
              variant="secondary"
              disabled={exportingAudit}
              onClick={() => void handleExportAuditZip()}
            >
              <FileArchive className="h-3.5 w-3.5" />
              {auditExportedOk ? t("common.saved") : t("governance.exportAuditZipBtn")}
            </Button>
          )}
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setShowActivateInput((v) => !v)}
          >
            <KeyRound className="h-3.5 w-3.5" />
            {activatedOk ? t("common.saved") : t("governance.importLicenseBtn")}
          </Button>
        </div>
      </div>

      {entitlements.licenseState.status === "expired" && (
        <div className="rounded-xl border border-amber-500/30 bg-amber-500/10 p-3 text-xs text-amber-800 dark:text-amber-200">
          {t("governance.softDegradeNotice")}
        </div>
      )}

      {lockedKeys.length > 0 && (
        <div className="space-y-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 p-3">
          <div className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
            <Lock className="h-3.5 w-3.5 text-[var(--text-muted)]" />
            <span>{t("governance.activeLocksTitle", { count: lockedKeys.length })}</span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {lockedKeys.map((entry) => (
              <div
                key={entry.key}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px]"
              >
                <span className="font-mono text-[var(--text-primary)]">{entry.key}</span>
                <PolicyManagedBadge source={entry.source} />
              </div>
            ))}
          </div>
        </div>
      )}

      {sharedSources.length > 0 && (
        <div className="space-y-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 p-3">
          <div className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
            <Database className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>{t("governance.sharedKbTitle", { count: sharedSources.length })}</span>
          </div>
          <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs">
            {sharedSources.map((kb) => (
              <div
                key={kb.sourceId}
                className="flex flex-wrap items-center justify-between gap-2 px-3 py-2"
              >
                <div>
                  <span className="font-medium text-[var(--text-primary)]">{kb.label}</span>
                  {kb.version && (
                    <span className="ml-1.5 font-mono text-[11px] text-[var(--text-muted)]">
                      v{kb.version}
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                  <span className="font-mono tabular-nums">
                    {kb.docCount} docs · {kb.totalEstimatedTokens.toLocaleString()} tok
                  </span>
                  <CheckCircle2 className="h-3.5 w-3.5 text-emerald-500" />
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {showActivateInput && (
        <div className="space-y-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 text-xs">
          <div className="font-medium text-[var(--text-secondary)]">
            {t("governance.pasteLicenseLabel")}
          </div>
          <textarea
            rows={3}
            value={licenseDraft}
            onChange={(e) => setLicenseDraft(e.target.value)}
            placeholder='{"payload": "...", "ed25519Signature": "..."}'
            className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 font-mono text-xs"
          />
          {activationError && (
            <div className="text-red-600 dark:text-red-400">{activationError}</div>
          )}
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={() => setShowActivateInput(false)}>
              {t("common.cancel")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={activating}
              onClick={() => void handleActivate()}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${activating ? "animate-spin" : ""}`} />
              {t("governance.verifyLicenseBtn")}
            </Button>
          </div>
        </div>
      )}
    </Card>
  );
}
