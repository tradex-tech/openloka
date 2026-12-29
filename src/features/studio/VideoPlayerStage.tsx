import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Camera,
  Download,
  Film,
  FolderOpen,
  Pause,
  Play,
  Repeat,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import type { StudioAsset } from "@/core/types/ipc";
import { formatBytesCompact, isTauriRuntime, resolveAssetUrl } from "./studioUtils";

interface VideoPlayerStageProps {
  asset: StudioAsset;
  busy?: boolean;
  onExtractFrame: (pngDataUrl: string, timestampMs: number) => Promise<void>;
  onRevealAsset: (assetId: string) => void;
  onExportAsset: (assetId: string, targetPath: string) => Promise<void>;
}

const RATES = [0.5, 1, 1.5] as const;

function formatTimeSec(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return "0.0s";
  return `${sec.toFixed(1)}s`;
}

export function VideoPlayerStage({
  asset,
  busy = false,
  onExtractFrame,
  onRevealAsset,
  onExportAsset,
}: VideoPlayerStageProps) {
  const { t } = useTranslation();
  const videoRef = useRef<HTMLVideoElement>(null);
  const [playing, setPlaying] = useState(false);
  const [loop, setLoop] = useState(true);
  const [rate, setRate] = useState<(typeof RATES)[number]>(1);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(
    asset.durationMs ? Number(asset.durationMs) / 1000 : 0,
  );
  const [extracting, setExtracting] = useState(false);

  const srcUrl = resolveAssetUrl(asset.filePath);
  const posterUrl = resolveAssetUrl(asset.thumbPath);

  useEffect(() => {
    setPlaying(false);
    setCurrentTime(0);
    setDuration(asset.durationMs ? Number(asset.durationMs) / 1000 : 0);
  }, [asset.id, asset.durationMs]);

  useEffect(() => {
    if (videoRef.current) {
      videoRef.current.playbackRate = rate;
    }
  }, [rate]);

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      void v.play().catch(() => {});
    } else {
      v.pause();
    }
  };

  const handleExtract = async () => {
    const v = videoRef.current;
    if (!v || extracting || busy) return;
    setExtracting(true);
    try {
      const w = v.videoWidth || asset.width || 832;
      const h = v.videoHeight || asset.height || 480;
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(v, 0, 0, w, h);
      const dataUrl = canvas.toDataURL("image/png");
      await onExtractFrame(dataUrl, Math.round(v.currentTime * 1000));
    } finally {
      setExtracting(false);
    }
  };

  const handleExport = async () => {
    if (!isTauriRuntime()) return;
    const ext = asset.filePath.toLowerCase().endsWith(".mp4") ? "mp4" : "webm";
    const target = await save({
      defaultPath: `openloka-video-${asset.id.slice(0, 8)}.${ext}`,
      filters: [{ name: "Video", extensions: [ext] }],
    });
    if (typeof target === "string" && target) {
      await onExportAsset(asset.id, target);
    }
  };

  return (
    <div className="flex h-full min-h-0 w-full flex-col items-center justify-center gap-3 overflow-hidden px-2">
      <div className="relative flex min-h-0 flex-1 w-full items-center justify-center overflow-hidden">
        <video
          ref={videoRef}
          src={srcUrl || undefined}
          poster={posterUrl || undefined}
          loop={loop}
          playsInline
          onClick={togglePlay}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onTimeUpdate={(e) => setCurrentTime(e.currentTarget.currentTime)}
          onLoadedMetadata={(e) => {
            if (Number.isFinite(e.currentTarget.duration) && e.currentTarget.duration > 0) {
              setDuration(e.currentTarget.duration);
            }
          }}
          className="max-h-full max-w-full rounded-2xl border border-[var(--border-subtle)] bg-black object-contain shadow-sm cursor-pointer"
        />
      </div>

      {/* Unified non-overlapping playback & frame-extract bar */}
      <div className="bento-card flex w-full max-w-4xl flex-col gap-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs">
        <div className="flex w-full items-center gap-2.5">
          <button
            type="button"
            onClick={togglePlay}
            aria-label={playing ? t("studio.video.pause") : t("studio.video.play")}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-[var(--cta)] text-[var(--on-cta)] hover:bg-[var(--cta-hover)] cursor-pointer"
          >
            {playing ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5 ml-0.5" />}
          </button>

          <input
            type="range"
            min={0}
            max={Math.max(duration, 0.1)}
            step={0.05}
            value={Math.min(currentTime, Math.max(duration, 0.1))}
            onChange={(e) => {
              const next = Number(e.target.value);
              setCurrentTime(next);
              if (videoRef.current) videoRef.current.currentTime = next;
            }}
            className="min-w-0 flex-1 accent-[var(--accent)] cursor-pointer"
          />

          <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
            {formatTimeSec(currentTime)} / {formatTimeSec(duration)}
          </span>

          <button
            type="button"
            onClick={() => setLoop((v) => !v)}
            title={t("studio.video.loop")}
            aria-pressed={loop}
            className={`shrink-0 rounded-full p-1.5 transition cursor-pointer ${
              loop
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "text-[var(--text-muted)] hover:bg-[var(--bg-muted)]"
            }`}
          >
            <Repeat className="h-3.5 w-3.5" />
          </button>

          <div className="inline-flex shrink-0 items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5">
            {RATES.map((r) => (
              <button
                key={r}
                type="button"
                onClick={() => setRate(r)}
                className={`rounded-full px-2 py-0.5 font-mono text-[10px] transition cursor-pointer ${
                  rate === r
                    ? "bg-[var(--bg-surface)] font-semibold text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                }`}
              >
                {r}x
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
          <div className="flex items-center gap-1.5">
            <Badge className="font-mono tabular-nums">
              <Film className="mr-1 h-3 w-3 text-[var(--accent)]" />
              {asset.width}x{asset.height}
            </Badge>
            {duration > 0 && (
              <Badge className="font-mono tabular-nums">{formatTimeSec(duration)}</Badge>
            )}
            <Badge className="font-mono tabular-nums">
              {formatBytesCompact(Number(asset.fileSizeBytes))}
            </Badge>
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <Button
              size="sm"
              variant="primary"
              disabled={extracting || busy}
              onClick={() => void handleExtract()}
            >
              <Camera className="h-3.5 w-3.5" />
              <span>{t("studio.video.extractFrame")}</span>
            </Button>
            <Button size="sm" variant="secondary" onClick={() => void handleExport()}>
              <Download className="h-3.5 w-3.5" />
              <span>{t("studio.export")}</span>
            </Button>
            <Button
              size="sm"
              variant="ghost"
              aria-label={t("studio.openFolder")}
              onClick={() => onRevealAsset(asset.id)}
            >
              <FolderOpen className="h-3.5 w-3.5" />
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
