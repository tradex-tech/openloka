import { useTranslation } from "react-i18next";
import { Film } from "lucide-react";
import { Modal } from "@/core/components/Modal";
import { SegmentedControl } from "@/core/components/SegmentedControl";

export type StudioVideoRes = "480p" | "720p";
export type StudioVideoDurationSec = 2 | 4 | 5;
export type StudioVideoFps = 16 | 24;
export type StudioVideoRife = 1 | 2 | 3;

export function computeVideoDimensionsAndFrames(
  videoRes: StudioVideoRes,
  videoDurationSec: StudioVideoDurationSec,
  videoFps: StudioVideoFps,
) {
  const width = videoRes === "720p" ? 1280 : 832;
  const height = videoRes === "720p" ? 720 : 480;
  const rawFrames = videoDurationSec * videoFps + 1;
  // Wan/LTX expect 4k+1 frames.
  const frames = Math.max(5, Math.round((rawFrames - 1) / 4) * 4 + 1);
  return { width, height, frames };
}

export function VideoParamBar({
  isImageToVideo,
  videoRes,
  videoDurationSec,
  videoFps,
  videoRife,
  onChangeVideoRes,
  onChangeVideoDurationSec,
  onChangeVideoFps,
  onChangeVideoRife,
}: {
  isImageToVideo: boolean;
  videoRes: StudioVideoRes;
  videoDurationSec: StudioVideoDurationSec;
  videoFps: StudioVideoFps;
  videoRife: StudioVideoRife;
  onChangeVideoRes: (v: StudioVideoRes) => void;
  onChangeVideoDurationSec: (v: StudioVideoDurationSec) => void;
  onChangeVideoFps: (v: StudioVideoFps) => void;
  onChangeVideoRife: (v: StudioVideoRife) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 px-2.5 py-1.5 text-[11px]">
      <div className="flex items-center gap-2 text-[var(--text-secondary)]">
        <Film className="h-3.5 w-3.5 text-[var(--accent)]" />
        <span className="font-medium text-[var(--text-primary)]">
          {isImageToVideo ? t("studio.video.modeI2v") : t("studio.video.modeT2v")}
        </span>
      </div>
      <div className="flex flex-wrap items-center gap-1.5">
        <SegmentedControl<StudioVideoRes>
          size="xs"
          value={videoRes}
          onChange={onChangeVideoRes}
          ariaLabel={t("studio.video.resolution")}
          options={[
            { value: "480p", label: "480p" },
            { value: "720p", label: "720p" },
          ]}
        />
        <SegmentedControl<string>
          size="xs"
          value={String(videoDurationSec)}
          onChange={(v) => onChangeVideoDurationSec(Number(v) as StudioVideoDurationSec)}
          ariaLabel={t("studio.video.duration")}
          options={[
            { value: "2", label: "2s" },
            { value: "4", label: "4s" },
            { value: "5", label: "5s" },
          ]}
        />
        <SegmentedControl<string>
          size="xs"
          value={String(videoFps)}
          onChange={(v) => onChangeVideoFps(Number(v) as StudioVideoFps)}
          ariaLabel="FPS"
          options={[
            { value: "16", label: "16 fps" },
            { value: "24", label: "24 fps" },
          ]}
        />
        <span title={t("studio.video.rifeHint")} className="inline-flex">
          <SegmentedControl<string>
            size="xs"
            value={String(videoRife)}
            onChange={(v) => onChangeVideoRife(Number(v) as StudioVideoRife)}
            ariaLabel={t("studio.video.rifeLabel")}
            options={[
              { value: "1", label: t("studio.video.rifeOff") },
              { value: "2", label: t("studio.video.rife2x") },
              { value: "3", label: t("studio.video.rife3x") },
            ]}
          />
        </span>
      </div>
    </div>
  );
}

export function VideoWarningModal({
  open,
  onClose,
  onProceed,
}: {
  open: boolean;
  onClose: () => void;
  onProceed: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal
      open={open}
      title={t("studio.video.warnTitle")}
      onClose={onClose}
      closeLabel={t("common.close")}
    >
      <div className="space-y-4">
        <p className="text-sm text-[var(--text-secondary)]">{t("studio.video.warnBody")}</p>
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] cursor-pointer"
          >
            {t("common.cancel")}
          </button>
          <button
            type="button"
            onClick={onProceed}
            className="rounded-lg bg-[var(--cta)] px-3 py-1.5 text-xs font-medium text-[var(--on-cta)] cursor-pointer"
          >
            {t("studio.video.warnProceed")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
