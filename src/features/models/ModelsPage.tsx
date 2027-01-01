import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { tauriClient } from "@/core/ipc/tauriClient";
import type {
  DownloadStatus,
  DownloadTask,
  RemoteModelResult,
  StudioDownloadTask,
} from "@/core/types/ipc";
import { DownloadQueue } from "./DownloadQueue";
import { findActiveLlmTask } from "./downloadMatch";
import { HardwareBudgetBanner } from "./HardwareBudgetBanner";
import { LocalScanPanel } from "./LocalScanPanel";
import { PreFlightPreviewModal } from "./PreFlightPreviewModal";
import { RemoteSearch } from "./RemoteSearch";
import { StudioModelCatalog } from "./StudioModelCatalog";

interface DownloadProgressEvent {
  taskId: string;
  downloadedBytes: number;
  totalBytes: number;
  speedBps: number;
  status: DownloadStatus;
}

interface ModelsPageProps {
  onLaunchModel: (modelId: string) => void;
  initialDomain?: "llm" | "image" | "video";
}

export function ModelsPage({ onLaunchModel, initialDomain = "llm" }: ModelsPageProps) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"local" | "discover" | "downloads">("local");
  const [domain, setDomain] = useState<"llm" | "image" | "video">(initialDomain);
  const [previewItem, setPreviewItem] = useState<RemoteModelResult | null>(null);
  const [downloads, setDownloads] = useState<DownloadTask[]>([]);
  const [studioDownloads, setStudioDownloads] = useState<StudioDownloadTask[]>([]);
  const downloadsRef = useRef<DownloadTask[]>(downloads);
  downloadsRef.current = downloads;

  useEffect(() => {
    setDomain(initialDomain);
  }, [initialDomain]);

  const syncDownloads = useCallback(async () => {
    try {
      const [llmList, studioList] = await Promise.all([
        tauriClient.listDownloads(),
        tauriClient.studioListDownloads(),
      ]);
      setDownloads(llmList);
      setStudioDownloads(studioList);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  useEffect(() => {
    void syncDownloads();

    let unlistenLlm: (() => void) | undefined;
    let unlistenStudio: (() => void) | undefined;

    void tauriClient
      .listen<DownloadProgressEvent>("hub://download-progress", (evt) => {
        const found = downloadsRef.current.some((d) => d.taskId === evt.taskId);
        setDownloads((prev) =>
          prev.map((d) =>
            d.taskId === evt.taskId
              ? {
                  ...d,
                  downloadedBytes: evt.downloadedBytes,
                  totalBytes: evt.totalBytes,
                  speedBps: evt.speedBps,
                  status: evt.status,
                }
              : d,
          ),
        );
        if (
          !found ||
          evt.status === "error" ||
          evt.status === "completed" ||
          evt.status === "paused" ||
          evt.status === "cancelled"
        ) {
          void syncDownloads();
        }
      })
      .then((fn) => {
        unlistenLlm = fn;
      });

    void tauriClient
      .onStudioDownloadProgress((evt) => {
        setStudioDownloads((prev) => {
          const exists = prev.some((p) => p.jobId === evt.jobId);
          if (!exists) return [evt, ...prev];
          return prev.map((p) => (p.jobId === evt.jobId ? evt : p));
        });
      })
      .then((fn) => {
        unlistenStudio = fn;
      });

    return () => {
      unlistenLlm?.();
      unlistenStudio?.();
    };
  }, [syncDownloads]);

  const handleStartDownload = async (item: RemoteModelResult, includeAccelerator = true) => {
    try {
      const task = await tauriClient.startDownload(
        item.repoId,
        item.filename,
        item.mirror,
        item.expectedSha256 ?? null,
        includeAccelerator,
      );
      setDownloads((prev) => [task, ...prev.filter((p) => p.taskId !== task.taskId)]);
      setTab("downloads");
    } catch {
      // handled cleanly by backend events
    }
  };

  const totalDownloadCount = downloads.length + studioDownloads.length;

  return (
    <div className="mx-auto max-w-[1360px] space-y-4">
      {/* Persistent Hardware Budget Banner — always visible across all tabs and domains */}
      <HardwareBudgetBanner />

      {/* Scheme A: Single-row action tabs + right-side model domain switcher */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <SegmentedControl
          variant="primary"
          size="sm"
          value={tab}
          onChange={setTab}
          ariaLabel={t("nav.models")}
          options={(["local", "discover", "downloads"] as const).map((k) => {
            const labelKey =
              k === "local"
                ? "models.tabLocal"
                : k === "discover"
                  ? "models.tabDiscover"
                  : "models.tabDownloads";
            const count =
              k === "downloads" && totalDownloadCount > 0 ? ` (${totalDownloadCount})` : "";
            return {
              value: k,
              label: `${t(labelKey)}${count}`,
            };
          })}
        />

        {tab !== "downloads" && (
          <SegmentedControl
            variant="subtle"
            size="sm"
            value={domain}
            onChange={setDomain}
            ariaLabel={t("studio.models.domainImageShort")}
            options={[
              { value: "llm", label: t("studio.models.domainLlmShort") },
              { value: "image", label: t("studio.models.domainImageShort") },
              { value: "video", label: t("studio.models.domainVideoShort") },
            ]}
          />
        )}
      </div>

      {tab === "downloads" ? (
        <DownloadQueue
          tasks={downloads}
          studioTasks={studioDownloads}
          onGoToDiscover={() => setTab("discover")}
          onPause={(id) => void tauriClient.pauseDownload(id).finally(() => void syncDownloads())}
          onResume={(id) => void tauriClient.resumeDownload(id).finally(() => void syncDownloads())}
          onCancel={(id) => void tauriClient.cancelDownload(id).finally(() => void syncDownloads())}
          onRemove={(id) => {
            setDownloads((prev) => prev.filter((d) => d.taskId !== id));
            void tauriClient.removeDownload(id).finally(() => void syncDownloads());
          }}
          onPauseStudio={(jobId) => void tauriClient.studioPauseDownload(jobId)}
          onResumeStudio={(jobId) => void tauriClient.studioResumeDownload(jobId)}
          onCancelStudio={(jobId) => void tauriClient.studioCancelJob(jobId)}
          onRemoveStudio={(jobId) => {
            setStudioDownloads((prev) => prev.filter((d) => d.jobId !== jobId));
            void tauriClient.studioRemoveDownload(jobId).finally(() => void syncDownloads());
          }}
          onClearFinished={() => {
            const doneLlm = downloads
              .filter(
                (d) =>
                  d.status === "completed" ||
                  d.status === "cancelled" ||
                  d.status === "error",
              )
              .map((d) => d.taskId);
            const doneStudio = studioDownloads
              .filter(
                (d) =>
                  d.status === "completed" ||
                  d.status === "cancelled" ||
                  d.status === "error",
              )
              .map((d) => d.jobId);
            setDownloads((prev) => prev.filter((d) => !doneLlm.includes(d.taskId)));
            setStudioDownloads((prev) => prev.filter((d) => !doneStudio.includes(d.jobId)));
            void Promise.all([
              ...doneLlm.map((id) => tauriClient.removeDownload(id)),
              ...doneStudio.map((id) => tauriClient.studioRemoveDownload(id)),
            ]).finally(() => void syncDownloads());
          }}
        />
      ) : domain === "image" || domain === "video" ? (
        <StudioModelCatalog
          mode={tab}
          domain={domain}
          activeStudioDownloads={studioDownloads}
          onGoToDownloads={() => setTab("downloads")}
          onDownloadStarted={() => {
            void syncDownloads();
            setTab("downloads");
          }}
        />
      ) : (
        <>
          {tab === "local" && <LocalScanPanel onSelectModelToLaunch={onLaunchModel} />}
          {tab === "discover" && (
            <RemoteSearch
              activeDownloads={downloads}
              onGoToDownloads={() => setTab("downloads")}
              onPreview={setPreviewItem}
              onDownload={(item) => void handleStartDownload(item)}
              onLaunchModel={onLaunchModel}
            />
          )}
          <PreFlightPreviewModal
            item={previewItem}
            activeDownload={
              previewItem
                ? findActiveLlmTask(downloads, previewItem.repoId, previewItem.filename)
                : undefined
            }
            onGoToDownloads={() => {
              setPreviewItem(null);
              setTab("downloads");
            }}
            onClose={() => setPreviewItem(null)}
            onConfirmDownload={(item, includeAccelerator) =>
              void handleStartDownload(item, includeAccelerator)
            }
          />
        </>
      )}
    </div>
  );
}
