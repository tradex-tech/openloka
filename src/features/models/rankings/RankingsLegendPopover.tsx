import { useTranslation } from "react-i18next";
import { CheckCircle2, Download } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import { HelpIconTooltip } from "@/core/components/QuantBadge";
import { ratingBadgeClass } from "@/core/components/format";
import type {
  ExperienceRating,
  StudioCatalogItem,
  StudioDownloadTask,
} from "@/core/types/ipc";
import { ActiveDownloadButton, findActiveStudioTask } from "../downloadMatch";
import { ratingTooltipKeys } from "./useRankingsFilter";

export function RankingsScoreHeader({ bodyKey }: { bodyKey: string }) {
  const { t } = useTranslation();
  return (
    <span className="inline-flex items-center gap-1">
      {t("rankings.colOverall")}
      <HelpIconTooltip title={t("rankings.scoreHelp.title")} body={t(bodyKey)} />
    </span>
  );
}

export function RankingsRatingHeader({ withHelp = true }: { withHelp?: boolean }) {
  const { t } = useTranslation();
  if (!withHelp) {
    return <>{t("models.colRating")}</>;
  }
  return (
    <span className="inline-flex items-center gap-1">
      {t("models.colRating")}
      <HelpIconTooltip
        title={t("models.ratingHelp.headerTitle")}
        body={t("models.ratingHelp.headerBody")}
      />
    </span>
  );
}

export function RankingsRatingBadge({
  rating,
  reasonCode,
  withTooltip = true,
}: {
  rating?: ExperienceRating;
  reasonCode?: string | null;
  withTooltip?: boolean;
}) {
  const { t } = useTranslation();
  if (!rating) {
    return <span className="text-[var(--text-muted)]">—</span>;
  }
  if (!withTooltip) {
    return <Badge className={ratingBadgeClass(rating)}>{t(`planner.ratings.${rating}`)}</Badge>;
  }
  const { titleKey, bodyKey } = ratingTooltipKeys(rating, reasonCode);
  return (
    <InfoTooltip title={t(titleKey)} body={t(bodyKey)}>
      <Badge className={`${ratingBadgeClass(rating)} cursor-help`}>
        {t(`planner.ratings.${rating}`)}
      </Badge>
    </InfoTooltip>
  );
}

export function StudioCatalogActionCell({
  isClosed,
  installed,
  catItem,
  activeStudioDownloads,
  onGoToDownloads,
  onDownloadCatalog,
}: {
  isClosed?: boolean;
  installed: boolean;
  catItem?: StudioCatalogItem;
  activeStudioDownloads: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}) {
  const { t } = useTranslation();
  if (isClosed) {
    return <span className="text-[var(--text-muted)]">—</span>;
  }
  if (installed) {
    return (
      <Badge className="border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
        <CheckCircle2 className="mr-1 h-3 w-3" />
        {t("studio.models.installedBadge")}
      </Badge>
    );
  }
  if (!catItem) {
    return <span className="text-[var(--text-muted)]">—</span>;
  }
  const active = findActiveStudioTask(activeStudioDownloads, catItem.id);
  if (active && onGoToDownloads) {
    return (
      <ActiveDownloadButton
        state={{
          status: active.status,
          downloadedBytes: Number(active.downloadedBytes),
          totalBytes: Number(active.totalBytes),
        }}
        onClick={onGoToDownloads}
      />
    );
  }
  return (
    <Button variant="primary" size="sm" onClick={() => onDownloadCatalog(catItem)}>
      <Download className="h-3.5 w-3.5" />
      {t("common.download")}
    </Button>
  );
}
