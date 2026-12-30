import { useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Download, FolderInput, FolderOpen, Package, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { formatBytes } from "@/core/components/format";
import { Modal } from "@/core/components/Modal";
import { ProgressBar } from "@/core/components/ProgressBar";
import { SelectPopover } from "@/core/components/SelectPopover";
import type { BackendKind, EngineRecord, EngineReleaseInfo } from "@/core/types/ipc";

export interface EngineInstallProgressEvent {
  releaseId: string;
  downloadedBytes: number;
  totalBytes: number;
  phase: "downloading" | "verifying" | "extracting" | "done";
}

interface LlamaEngineManagerCardProps {
  installed: EngineRecord[];
  releases: EngineReleaseInfo[];
  fetching: boolean;
  engineError: string | null;
  progress: EngineInstallProgressEvent | null;
  defaultBackend: BackendKind;
  onFetchReleases: () => void;
  onInstallRelease: (rel: EngineReleaseInfo) => void;
  onSetActive: (engineId: string) => void;
  onImportZip: (zipPath: string, backend: BackendKind) => Promise<boolean>;
}

export function LlamaEngineManagerCard({
  installed,
  releases,
  fetching,
  engineError,
  progress,
  defaultBackend,
  onFetchReleases,
  onInstallRelease,
  onSetActive,
  onImportZip,
}: LlamaEngineManagerCardProps) {
  const { t } = useTranslation();
  const [engineTab, setEngineTab] = useState<"installed" | "available">("installed");
  const [zipModalOpen, setZipModalOpen] = useState(false);
  const [zipPath, setZipPath] = useState("");
  const [zipBackend, setZipBackend] = useState<BackendKind>(defaultBackend);

  const activeEngine = installed.find((e) => e.isActive) ?? installed[0] ?? null;

  return (
    <>
      <Card className="space-y-4 p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Package className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("engines.title")}
              </h2>
              {activeEngine && (
                <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                  {activeEngine.version} · {activeEngine.backend.toUpperCase()}
                </Badge>
              )}
            </div>
            <p className="mt-1 text-xs text-[var(--text-muted)]">{t("engines.subtitle")}</p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" onClick={() => setZipModalOpen(true)}>
              <FolderInput className="h-3.5 w-3.5" />
              {t("engines.offlineImport")}
            </Button>
            <Button
              variant="primary"
              size="sm"
              onClick={() => {
                onFetchReleases();
                setEngineTab("available");
              }}
              disabled={fetching}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${fetching ? "animate-spin" : ""}`} />
              {fetching ? t("engines.fetching") : t("engines.fetchReleases")}
            </Button>
          </div>
        </div>

        {engineError && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {engineError}
          </div>
        )}

        {progress && (
          <div className="space-y-1.5 rounded-xl border border-[var(--accent)]/30 bg-[var(--accent-soft)] p-3">
            <div className="flex items-center justify-between text-xs font-medium tabular-nums">
              <span>
                {progress.releaseId} · {t(`engines.phase.${progress.phase}`)}
              </span>
              <span className="whitespace-nowrap">
                {formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}
              </span>
            </div>
            <ProgressBar value={progress.downloadedBytes} max={progress.totalBytes || 1} />
          </div>
        )}

        {releases.length > 0 && (
          <div className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-1">
            <button
              type="button"
              onClick={() => setEngineTab("installed")}
              className={`rounded-full px-3.5 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                engineTab === "installed"
                  ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t("engines.installed")} ({installed.length})
            </button>
            <button
              type="button"
              onClick={() => setEngineTab("available")}
              className={`rounded-full px-3.5 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                engineTab === "available"
                  ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t("engines.tabAvailable")} ({releases.length})
            </button>
          </div>
        )}

        {engineTab === "installed" || releases.length === 0 ? (
          <div className="overflow-x-auto rounded-xl border border-[var(--border-subtle)]">
            <table className="w-full border-collapse text-xs">
              <thead className="bg-[var(--bg-muted)]/70 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colVersion")}</th>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colBackend")}</th>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colPath")}</th>
                  <th className="px-4 py-2.5 text-right font-medium">{t("engines.colStatus")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {installed.length === 0 ? (
                  <tr>
                    <td colSpan={4} className="px-4 py-8 text-center text-[var(--text-muted)]">
                      {t("engines.noInstalled")}
                    </td>
                  </tr>
                ) : (
                  installed.map((rec) => (
                    <tr key={rec.id} className="transition hover:bg-[var(--bg-muted)]/40">
                      <td className="whitespace-nowrap px-4 py-3 font-semibold text-[var(--text-primary)]">
                        {rec.version}
                      </td>
                      <td className="px-4 py-3">
                        <Badge className="font-mono uppercase">{rec.backend}</Badge>
                      </td>
                      <td className="max-w-[380px] truncate px-4 py-3 font-mono text-[11px] text-[var(--text-muted)]">
                        {rec.binaryPath}
                      </td>
                      <td className="whitespace-nowrap px-4 py-3 text-right">
                        {rec.isActive ? (
                          <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                            {t("engines.activeBadge")}
                          </Badge>
                        ) : (
                          <Button size="sm" onClick={() => onSetActive(rec.id)}>
                            {t("engines.useVersion")}
                          </Button>
                        )}
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        ) : (
          <div className="max-h-72 overflow-auto rounded-xl border border-[var(--border-subtle)]">
            <table className="w-full border-collapse text-xs">
              <thead className="sticky top-0 bg-[var(--bg-muted)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colVersion")}</th>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colBackend")}</th>
                  <th className="px-4 py-2.5 text-right font-medium">{t("engines.colSize")}</th>
                  <th className="px-4 py-2.5 text-right font-medium">{t("engines.colStatus")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {releases.map((rel) => {
                  const isInstalled = installed.some((i) => i.id === rel.releaseId);
                  const isBusy = progress?.releaseId === rel.releaseId;
                  return (
                    <tr key={rel.releaseId} className="transition hover:bg-[var(--bg-muted)]/40">
                      <td className="whitespace-nowrap px-4 py-2.5 font-semibold text-[var(--text-primary)]">
                        {rel.version}
                      </td>
                      <td className="px-4 py-2.5">
                        <Badge className="font-mono uppercase">{rel.backend}</Badge>
                      </td>
                      <td className="whitespace-nowrap px-4 py-2.5 text-right font-mono tabular-nums text-[var(--text-muted)]">
                        {formatBytes(rel.sizeBytes)}
                      </td>
                      <td className="whitespace-nowrap px-4 py-2.5 text-right">
                        <Button
                          size="sm"
                          variant={isInstalled ? "secondary" : "primary"}
                          disabled={isBusy || progress !== null}
                          onClick={() => {
                            onInstallRelease(rel);
                            setEngineTab("installed");
                          }}
                        >
                          <Download className="h-3.5 w-3.5" />
                          {isBusy
                            ? t("engines.installing", {
                                phase: t(`engines.phase.${progress.phase}`),
                              })
                            : isInstalled
                              ? t("common.refresh")
                              : t("engines.install")}
                        </Button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      <Modal
        open={zipModalOpen}
        onClose={() => setZipModalOpen(false)}
        closeLabel={t("common.close")}
        title={t("engines.offlineTitle")}
      >
        <div className="space-y-4 text-xs">
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              value={zipPath}
              onChange={(e) => setZipPath(e.target.value)}
              placeholder={t("engines.offlinePlaceholder")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none focus:border-[var(--accent)]"
            />
            <Button
              onClick={() => {
                void openDialog({
                  multiple: false,
                  filters: [{ name: "Zip Archive", extensions: ["zip"] }],
                })
                  .then((sel) => {
                    if (typeof sel === "string" && sel.trim()) setZipPath(sel);
                  })
                  .catch(() => {});
              }}
            >
              <FolderOpen className="h-4 w-4" />
              {t("common.browse")}
            </Button>
          </div>
          <div className="flex items-center justify-between gap-3">
            <SelectPopover
              variant="field"
              value={zipBackend}
              ariaLabel={t("engines.colBackend")}
              className="w-36"
              onChange={(val) => setZipBackend(val as BackendKind)}
              options={[
                { value: "vulkan", label: "Vulkan" },
                { value: "cuda", label: "CUDA" },
                { value: "cpu", label: "CPU" },
              ]}
            />
            <div className="flex gap-2">
              <Button size="sm" onClick={() => setZipModalOpen(false)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                size="sm"
                onClick={() => {
                  void onImportZip(zipPath, zipBackend).then((ok) => {
                    if (ok) {
                      setZipPath("");
                      setZipModalOpen(false);
                      setEngineTab("installed");
                    }
                  });
                }}
              >
                {t("engines.offlineImport")}
              </Button>
            </div>
          </div>
        </div>
      </Modal>
    </>
  );
}
