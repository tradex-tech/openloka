import { useTranslation } from "react-i18next";
import { Download, Eye, Play } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import { ArchBadge, QuantBadge } from "@/core/components/QuantBadge";
import { formatGiB } from "@/core/components/format";
import type {
  DownloadTask,
  RankedImageItem,
  RankedLlmItem,
  RankedVideoItem,
  RemoteModelResult,
  StudioCatalogItem,
  StudioDownloadTask,
} from "@/core/types/ipc";
import { ActiveDownloadButton, findActiveLlmTask } from "../downloadMatch";
import { getStudioModelCapability, StudioCapabilityBadge } from "../studioCapability";
import { RankingsRatingBadge, StudioCatalogActionCell } from "./RankingsLegendPopover";

export function LlmRankingRow({
  item,
  rank,
  activeDownloads,
  onGoToDownloads,
  onPreview,
  onDownload,
  onLaunchModel,
}: {
  item: RankedLlmItem;
  rank: number;
  activeDownloads: DownloadTask[];
  onGoToDownloads?: () => void;
  onPreview: (item: RemoteModelResult) => void;
  onDownload: (item: RemoteModelResult) => void;
  onLaunchModel?: (modelId: string) => void;
}) {
  const { t } = useTranslation();
  const variant = item.bestVariant;
  const isClosed = !item.isOpenWeight;
  return (
    <tr
      className={`transition ${
        isClosed ? "bg-[var(--bg-muted)]/35 opacity-80" : "hover:bg-[var(--bg-muted)]/45"
      }`}
    >
      <td className="px-4 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-muted)]">
        {rank}
      </td>
      <td className="px-3 py-3 text-left">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {item.name}
          </span>
          {item.isNew && (
            <Badge className="border-sky-500/25 bg-sky-500/12 text-[10px] text-[var(--accent)]">
              {t("rankings.newBadge")}
            </Badge>
          )}
          {item.isMoe && <ArchBadge isMoe />}
          {isClosed && <Badge className="text-[10px]">{t("rankings.closedBadge")}</Badge>}
        </div>
        <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
          {item.provider} · {item.paramsLabel}
        </div>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-primary)]">
        <InfoTooltip title={item.name} body={item.sourceNote}>
          <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
            {Math.round(item.overallScore)}
          </span>
        </InfoTooltip>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {item.codingScore !== null ? (
          Math.round(item.codingScore)
        ) : (
          <span className="text-[var(--text-muted)]">—</span>
        )}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {item.reasoningScore !== null ? (
          Math.round(item.reasoningScore)
        ) : (
          <span className="text-[var(--text-muted)]">—</span>
        )}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        {variant ? (
          <div className="inline-flex items-center gap-2">
            <QuantBadge label={variant.quantLabel} tier={variant.quantQualityTier} />
            <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
              {formatGiB(variant.sizeBytes)}
            </span>
          </div>
        ) : (
          <span className="text-[var(--text-muted)]">—</span>
        )}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        {isClosed ? (
          <Badge>{t("rankings.cloudOnly")}</Badge>
        ) : (
          <RankingsRatingBadge
            rating={variant?.fit.rating}
            reasonCode={variant?.fit.reasonCode}
          />
        )}
      </td>
      <td className="whitespace-nowrap px-5 py-3 text-right">
        {isClosed || !variant ? (
          <span className="text-[var(--text-muted)]">—</span>
        ) : item.installedModelId && onLaunchModel ? (
          <Button
            variant="primary"
            size="sm"
            onClick={() => onLaunchModel(item.installedModelId!)}
          >
            <Play className="h-3.5 w-3.5" />
            {t("models.launchInChat")}
          </Button>
        ) : (
          <div className="inline-flex flex-nowrap items-center justify-end gap-1.5">
            <Button size="sm" title={t("models.preflightBtn")} onClick={() => onPreview(variant)}>
              <Eye className="h-3.5 w-3.5" />
              {t("models.preflightShort")}
            </Button>
            {(() => {
              const active = findActiveLlmTask(
                activeDownloads,
                variant.repoId,
                variant.filename,
              );
              if (active && onGoToDownloads) {
                return <ActiveDownloadButton state={active} onClick={onGoToDownloads} />;
              }
              return (
                <Button variant="primary" size="sm" onClick={() => onDownload(variant)}>
                  <Download className="h-3.5 w-3.5" />
                  {t("common.download")}
                </Button>
              );
            })()}
          </div>
        )}
      </td>
    </tr>
  );
}

export function ImageRankingRow({
  item,
  rank,
  catItem,
  activeStudioDownloads,
  onGoToDownloads,
  onDownloadCatalog,
}: {
  item: RankedImageItem;
  rank: number;
  catItem?: StudioCatalogItem;
  activeStudioDownloads: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}) {
  const { t } = useTranslation();
  const isClosed = !item.isOpenWeight;
  return (
    <tr
      className={`transition ${
        isClosed ? "bg-[var(--bg-muted)]/35 opacity-80" : "hover:bg-[var(--bg-muted)]/45"
      }`}
    >
      <td className="px-4 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-muted)]">
        {rank}
      </td>
      <td className="px-3 py-3 text-left">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {item.name}
          </span>
          {item.isNew && (
            <Badge className="border-sky-500/25 bg-sky-500/12 text-[10px] text-[var(--accent)]">
              {t("rankings.newBadge")}
            </Badge>
          )}
          {!isClosed && (
            <StudioCapabilityBadge
              capability={getStudioModelCapability(
                catItem?.family ?? item.catalogId ?? item.name,
                catItem?.role,
              )}
            />
          )}
          {isClosed && <Badge className="text-[10px]">{t("rankings.closedBadge")}</Badge>}
        </div>
        <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
          {item.provider}
          {catItem ? ` · ${catItem.components.length} ${t("studio.models.files")}` : ""}
        </div>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-primary)]">
        <InfoTooltip title={item.name} body={item.sourceNote}>
          <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
            {Math.round(item.overallScore)}
          </span>
        </InfoTooltip>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {item.t2iScore !== null ? Math.round(item.t2iScore) : <span className="text-[var(--text-muted)]">—</span>}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {item.editScore !== null ? Math.round(item.editScore) : <span className="text-[var(--text-muted)]">—</span>}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        {item.sizeBytes > 0 ? (
          <div className="inline-flex items-center gap-2">
            {catItem?.quantLabel && <QuantBadge label={catItem.quantLabel} />}
            <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
              {formatGiB(item.sizeBytes)}
            </span>
          </div>
        ) : (
          <span className="text-[var(--text-muted)]">—</span>
        )}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        {isClosed ? (
          <Badge>{t("rankings.cloudOnly")}</Badge>
        ) : (
          <RankingsRatingBadge rating={item.fit?.rating} />
        )}
      </td>
      <td className="whitespace-nowrap px-5 py-3 text-right">
        <StudioCatalogActionCell
          isClosed={isClosed}
          installed={Boolean(item.installed || catItem?.installed)}
          catItem={catItem}
          activeStudioDownloads={activeStudioDownloads}
          onGoToDownloads={onGoToDownloads}
          onDownloadCatalog={onDownloadCatalog}
        />
      </td>
    </tr>
  );
}

export function UnrankedStudioCatalogRow({
  catItem,
  variant,
  activeStudioDownloads,
  onGoToDownloads,
  onDownloadCatalog,
}: {
  catItem: StudioCatalogItem;
  variant: "image" | "video";
  activeStudioDownloads: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}) {
  const { t } = useTranslation();
  return (
    <tr className="transition hover:bg-[var(--bg-muted)]/45">
      <td className="px-4 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
        —
      </td>
      <td className="px-3 py-3 text-left">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {catItem.displayName}
          </span>
          {variant === "image" ? (
            <>
              <StudioCapabilityBadge
                capability={getStudioModelCapability(catItem.family, catItem.role)}
              />
              <Badge className="text-[10px]">{t("rankings.classicBadge")}</Badge>
            </>
          ) : (
            <Badge className="border-sky-500/25 bg-sky-500/12 text-[10px] text-[var(--accent)]">
              {t("studio.video.compactBadge")}
            </Badge>
          )}
        </div>
        <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
          {t(catItem.descriptionKey)} · {catItem.components.length} {t("studio.models.files")}
        </div>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
        {variant === "image" ? (
          <InfoTooltip title={catItem.displayName} body={t("rankings.classicUnrankedNote")}>
            <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
              —
            </span>
          </InfoTooltip>
        ) : (
          "—"
        )}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
        —
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
        —
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        <div className="inline-flex items-center gap-2">
          {catItem.quantLabel && <QuantBadge label={catItem.quantLabel} />}
          <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
            {formatGiB(Number(catItem.totalSizeBytes))}
          </span>
        </div>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        <RankingsRatingBadge rating={catItem.fit.rating} withTooltip={variant === "image"} />
      </td>
      <td className="whitespace-nowrap px-5 py-3 text-right">
        <StudioCatalogActionCell
          installed={catItem.installed}
          catItem={catItem}
          activeStudioDownloads={activeStudioDownloads}
          onGoToDownloads={onGoToDownloads}
          onDownloadCatalog={onDownloadCatalog}
        />
      </td>
    </tr>
  );
}

export function VideoRankingRow({
  item,
  rank,
  catItem,
  activeStudioDownloads,
  onGoToDownloads,
  onDownloadCatalog,
}: {
  item: RankedVideoItem;
  rank: number;
  catItem?: StudioCatalogItem;
  activeStudioDownloads: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}) {
  const { t } = useTranslation();
  const isClosed = !item.isOpenWeight;
  return (
    <tr
      className={`transition ${
        isClosed ? "bg-[var(--bg-muted)]/35 opacity-80" : "hover:bg-[var(--bg-muted)]/45"
      }`}
    >
      <td className="px-4 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-muted)]">
        {rank}
      </td>
      <td className="px-3 py-3 text-left">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {item.name}
          </span>
          {item.isNew && (
            <Badge className="border-sky-500/25 bg-sky-500/12 text-[10px] text-[var(--accent)]">
              {t("rankings.newBadge")}
            </Badge>
          )}
          {isClosed && <Badge className="text-[10px]">{t("rankings.closedBadge")}</Badge>}
        </div>
        <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
          {item.provider}
          {catItem ? ` · ${catItem.components.length} ${t("studio.models.files")}` : ""}
        </div>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-primary)]">
        <InfoTooltip title={item.name} body={item.sourceNote}>
          <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
            {Math.round(item.overallScore)}
          </span>
        </InfoTooltip>
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {item.t2vScore !== null ? Math.round(item.t2vScore) : <span className="text-[var(--text-muted)]">—</span>}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
        {item.i2vScore !== null ? Math.round(item.i2vScore) : <span className="text-[var(--text-muted)]">—</span>}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        {item.sizeBytes > 0 ? (
          <div className="inline-flex items-center gap-2">
            {catItem?.quantLabel && <QuantBadge label={catItem.quantLabel} />}
            <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
              {formatGiB(item.sizeBytes)}
            </span>
          </div>
        ) : (
          <span className="text-[var(--text-muted)]">—</span>
        )}
      </td>
      <td className="whitespace-nowrap px-3 py-3 text-left">
        {isClosed ? (
          <Badge>{t("rankings.cloudOnly")}</Badge>
        ) : (
          <RankingsRatingBadge rating={item.fit?.rating} withTooltip={false} />
        )}
      </td>
      <td className="whitespace-nowrap px-5 py-3 text-right">
        <StudioCatalogActionCell
          isClosed={isClosed}
          installed={Boolean(item.installed || catItem?.installed)}
          catItem={catItem}
          activeStudioDownloads={activeStudioDownloads}
          onGoToDownloads={onGoToDownloads}
          onDownloadCatalog={onDownloadCatalog}
        />
      </td>
    </tr>
  );
}
