import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Card } from "@/core/components/Card";
import type {
  DownloadTask,
  MirrorId,
  RemoteModelResult,
  StudioCatalogItem,
  StudioDownloadTask,
  StudioModelCapability,
} from "@/core/types/ipc";
import {
  RankingsRatingHeader,
  RankingsScoreHeader,
} from "./rankings/RankingsLegendPopover";
import {
  ImageRankingRow,
  LlmRankingRow,
  UnrankedStudioCatalogRow,
  VideoRankingRow,
} from "./rankings/RankingsRow";
import {
  ImageCapabilityFilterPills,
  RankingsEmptyScope,
  RankingsFooter,
  RankingsLoadingCard,
  RankingsToolbar,
} from "./rankings/RankingsToolbar";
import {
  type HardwareScope,
  type ImageSortKey,
  type LlmSortKey,
  type VideoSortKey,
  useFilteredImageRankings,
  useFilteredLlmRankings,
  useFilteredVideoRankings,
  useRankings,
} from "./rankings/useRankingsFilter";

interface LlmRankingsBoardProps {
  mirror: MirrorId;
  activeDownloads?: DownloadTask[];
  onGoToDownloads?: () => void;
  onPreview: (item: RemoteModelResult) => void;
  onDownload: (item: RemoteModelResult) => void;
  onLaunchModel?: (modelId: string) => void;
}

export function LlmRankingsBoard({
  mirror,
  activeDownloads = [],
  onGoToDownloads,
  onPreview,
  onDownload,
  onLaunchModel,
}: LlmRankingsBoardProps) {
  const { t } = useTranslation();
  const { snapshot, loading, refreshing, refresh } = useRankings(mirror);
  const [sortBy, setSortBy] = useState<LlmSortKey>("overall");
  const [scope, setScope] = useState<HardwareScope>("fast_smooth");
  const [showClosed, setShowClosed] = useState(false);

  const visibleItems = useFilteredLlmRankings(snapshot, sortBy, scope, showClosed);

  if (loading && !snapshot) return <RankingsLoadingCard />;
  if (!snapshot) return null;

  const sortOptions = (["overall", "coding", "reasoning", "lightweight"] as const).map((key) => ({
    key,
    label: t(`rankings.llmSort.${key}`),
  }));

  return (
    <Card className="overflow-hidden p-0!">
      <RankingsToolbar
        title={t("rankings.llmTitle")}
        count={visibleItems.length}
        scope={scope}
        onChangeScope={setScope}
        sortBy={sortBy}
        sortOptions={sortOptions}
        onChangeSortBy={setSortBy}
        showClosed={showClosed}
        onChangeShowClosed={setShowClosed}
      />

      <div className="overflow-x-auto">
        {visibleItems.length === 0 ? (
          <RankingsEmptyScope scope={scope} onExpandScope={() => setScope("include_slow")} />
        ) : (
          <table className="w-full min-w-[920px] table-fixed border-collapse text-xs">
            <colgroup>
              <col className="w-[52px]" />
              <col />
              <col className="w-[72px]" />
              <col className="w-[72px]" />
              <col className="w-[72px]" />
              <col className="w-[178px]" />
              <col className="w-[124px]" />
              <col className="w-[186px]" />
            </colgroup>
            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-4 py-2.5 text-left font-medium">#</th>
                <th className="px-3 py-2.5 text-left font-medium">{t("models.colModel")}</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <RankingsScoreHeader bodyKey="rankings.scoreHelp.llmBody" />
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colCoding")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colReasoning")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colRecommendedQuant")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <RankingsRatingHeader />
                </th>
                <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                  {t("models.colActions")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {visibleItems.map((item, idx) => (
                <LlmRankingRow
                  key={item.id}
                  item={item}
                  rank={idx + 1}
                  activeDownloads={activeDownloads}
                  onGoToDownloads={onGoToDownloads}
                  onPreview={onPreview}
                  onDownload={onDownload}
                  onLaunchModel={onLaunchModel}
                />
              ))}
            </tbody>
          </table>
        )}
      </div>

      <RankingsFooter snapshot={snapshot} refreshing={refreshing} onRefresh={refresh} />
    </Card>
  );
}

interface ImageRankingsBoardProps {
  mirror: MirrorId;
  catalog: StudioCatalogItem[];
  activeStudioDownloads?: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}

export function ImageRankingsBoard({
  mirror,
  catalog,
  activeStudioDownloads = [],
  onGoToDownloads,
  onDownloadCatalog,
}: ImageRankingsBoardProps) {
  const { t } = useTranslation();
  const { snapshot, loading, refreshing, refresh } = useRankings(mirror);
  const [sortBy, setSortBy] = useState<ImageSortKey>("overall");
  const [scope, setScope] = useState<HardwareScope>("fast_smooth");
  const [capFilter, setCapFilter] = useState<"all" | StudioModelCapability>("all");
  const [showClosed, setShowClosed] = useState(false);

  const { catalogById, visibleItems, visibleClassic } = useFilteredImageRankings(
    snapshot,
    catalog,
    sortBy,
    scope,
    capFilter,
    showClosed,
  );

  if (loading && !snapshot) return <RankingsLoadingCard />;
  if (!snapshot) return null;

  const sortOptions = (["overall", "t2i", "edit"] as const).map((key) => ({
    key,
    label: t(`rankings.imageSort.${key}`),
  }));

  return (
    <Card className="overflow-hidden p-0!">
      <RankingsToolbar
        title={t("rankings.imageTitle")}
        count={visibleItems.length + visibleClassic.length}
        scope={scope}
        onChangeScope={setScope}
        sortBy={sortBy}
        sortOptions={sortOptions}
        onChangeSortBy={setSortBy}
        showClosed={showClosed}
        onChangeShowClosed={setShowClosed}
        extraFilterSlot={
          <ImageCapabilityFilterPills capFilter={capFilter} onChangeCapFilter={setCapFilter} />
        }
      />

      <div className="overflow-x-auto">
        {visibleItems.length === 0 && visibleClassic.length === 0 ? (
          <RankingsEmptyScope scope={scope} onExpandScope={() => setScope("include_slow")} />
        ) : (
          <table className="w-full min-w-[920px] table-fixed border-collapse text-xs">
            <colgroup>
              <col className="w-[52px]" />
              <col />
              <col className="w-[72px]" />
              <col className="w-[76px]" />
              <col className="w-[76px]" />
              <col className="w-[178px]" />
              <col className="w-[124px]" />
              <col className="w-[144px]" />
            </colgroup>
            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-4 py-2.5 text-left font-medium">#</th>
                <th className="px-3 py-2.5 text-left font-medium">{t("models.colModel")}</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <RankingsScoreHeader bodyKey="rankings.scoreHelp.imageBody" />
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colT2i")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colEdit")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colRecommendedQuant")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <RankingsRatingHeader />
                </th>
                <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                  {t("models.colActions")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {visibleItems.map((item, idx) => (
                <ImageRankingRow
                  key={item.id}
                  item={item}
                  rank={idx + 1}
                  catItem={item.catalogId ? catalogById.get(item.catalogId) : undefined}
                  activeStudioDownloads={activeStudioDownloads}
                  onGoToDownloads={onGoToDownloads}
                  onDownloadCatalog={onDownloadCatalog}
                />
              ))}
              {visibleClassic.map((catItem) => (
                <UnrankedStudioCatalogRow
                  key={catItem.id}
                  catItem={catItem}
                  variant="image"
                  activeStudioDownloads={activeStudioDownloads}
                  onGoToDownloads={onGoToDownloads}
                  onDownloadCatalog={onDownloadCatalog}
                />
              ))}
            </tbody>
          </table>
        )}
      </div>

      <RankingsFooter snapshot={snapshot} refreshing={refreshing} onRefresh={refresh} />
    </Card>
  );
}

interface VideoRankingsBoardProps {
  mirror: MirrorId;
  catalog: StudioCatalogItem[];
  activeStudioDownloads?: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}

export function VideoRankingsBoard({
  mirror,
  catalog,
  activeStudioDownloads = [],
  onGoToDownloads,
  onDownloadCatalog,
}: VideoRankingsBoardProps) {
  const { t } = useTranslation();
  const { snapshot, loading, refreshing, refresh } = useRankings(mirror);
  const [sortBy, setSortBy] = useState<VideoSortKey>("overall");
  const [scope, setScope] = useState<HardwareScope>("include_slow");
  const [showClosed, setShowClosed] = useState(false);

  const { catalogById, visibleItems, visibleUnrankedCatalog } = useFilteredVideoRankings(
    snapshot,
    catalog,
    sortBy,
    scope,
    showClosed,
  );

  if (loading && !snapshot) return <RankingsLoadingCard />;
  if (!snapshot) return null;

  const sortOptions = (["overall", "t2v", "i2v"] as const).map((key) => ({
    key,
    label: t(`rankings.videoSort.${key}`),
  }));

  return (
    <Card className="overflow-hidden p-0!">
      <RankingsToolbar
        title={t("rankings.videoTitle")}
        count={visibleItems.length + visibleUnrankedCatalog.length}
        scope={scope}
        onChangeScope={setScope}
        sortBy={sortBy}
        sortOptions={sortOptions}
        onChangeSortBy={setSortBy}
        showClosed={showClosed}
        onChangeShowClosed={setShowClosed}
      />

      <div className="overflow-x-auto">
        {visibleItems.length === 0 && visibleUnrankedCatalog.length === 0 ? (
          <RankingsEmptyScope scope={scope} onExpandScope={() => setScope("include_slow")} />
        ) : (
          <table className="w-full min-w-[920px] table-fixed border-collapse text-xs">
            <colgroup>
              <col className="w-[52px]" />
              <col />
              <col className="w-[72px]" />
              <col className="w-[76px]" />
              <col className="w-[76px]" />
              <col className="w-[178px]" />
              <col className="w-[124px]" />
              <col className="w-[144px]" />
            </colgroup>
            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-4 py-2.5 text-left font-medium">#</th>
                <th className="px-3 py-2.5 text-left font-medium">{t("models.colModel")}</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <RankingsScoreHeader bodyKey="rankings.scoreHelp.videoBody" />
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colT2v")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colI2v")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colRecommendedQuant")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <RankingsRatingHeader withHelp={false} />
                </th>
                <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                  {t("models.colActions")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {visibleItems.map((item, idx) => (
                <VideoRankingRow
                  key={item.id}
                  item={item}
                  rank={idx + 1}
                  catItem={item.catalogId ? catalogById.get(item.catalogId) : undefined}
                  activeStudioDownloads={activeStudioDownloads}
                  onGoToDownloads={onGoToDownloads}
                  onDownloadCatalog={onDownloadCatalog}
                />
              ))}
              {visibleUnrankedCatalog.map((catItem) => (
                <UnrankedStudioCatalogRow
                  key={catItem.id}
                  catItem={catItem}
                  variant="video"
                  activeStudioDownloads={activeStudioDownloads}
                  onGoToDownloads={onGoToDownloads}
                  onDownloadCatalog={onDownloadCatalog}
                />
              ))}
            </tbody>
          </table>
        )}
      </div>

      <RankingsFooter snapshot={snapshot} refreshing={refreshing} onRefresh={refresh} />
    </Card>
  );
}
