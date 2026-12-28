import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, Copy, Download, ShieldCheck } from "lucide-react";
import { Button } from "@/core/components/Button";
import { Modal } from "@/core/components/Modal";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import type { ArenaScorecardBundle } from "@/core/types/ipc";

interface ScorecardModalProps {
  open: boolean;
  bundle: ArenaScorecardBundle | null;
  onClose: () => void;
}

type ScorecardView = "visual" | "markdown" | "json";

function triggerDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function svgToPngBlob(svg: string): Promise<Blob | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const scale = 2;
      const canvas = document.createElement("canvas");
      canvas.width = (img.naturalWidth || 880) * scale;
      canvas.height = (img.naturalHeight || 360) * scale;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        resolve(null);
        return;
      }
      ctx.scale(scale, scale);
      ctx.drawImage(img, 0, 0);
      canvas.toBlob((blob) => resolve(blob), "image/png");
    };
    img.onerror = () => resolve(null);
    img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  });
}

export function ScorecardModal({ open, bundle, onClose }: ScorecardModalProps) {
  const { t } = useTranslation();
  const [view, setView] = useState<ScorecardView>("visual");
  const [copiedKey, setCopiedKey] = useState<"md" | "json" | null>(null);

  if (!bundle) return null;

  const jsonText = JSON.stringify(bundle.scorecard, null, 2);
  const dateTag = bundle.scorecard.generatedDate || "scorecard";

  const copyText = async (text: string, key: "md" | "json") => {
    await navigator.clipboard.writeText(text);
    setCopiedKey(key);
    setTimeout(() => setCopiedKey(null), 1600);
  };

  const handleDownloadSvg = () => {
    triggerDownload(
      new Blob([bundle.svg], { type: "image/svg+xml;charset=utf-8" }),
      `openloom-scorecard-${dateTag}.svg`,
    );
  };

  const handleDownloadPng = async () => {
    const blob = await svgToPngBlob(bundle.svg);
    if (blob) {
      triggerDownload(blob, `openloom-scorecard-${dateTag}.png`);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={t("arena.scorecardTitle")}
      closeLabel={t("common.close")}
      maxWidthClass="max-w-4xl"
    >
      <div className="space-y-4">
        <div className="flex items-start gap-2.5 rounded-xl border border-emerald-500/25 bg-emerald-500/8 px-3.5 py-2.5 text-xs text-[var(--text-secondary)]">
          <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent-emerald)]" />
          <span>{t("arena.scorecardPrivacy")}</span>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <SegmentedControl<ScorecardView>
            value={view}
            onChange={setView}
            options={[
              { value: "visual", label: t("arena.viewVisual") },
              { value: "markdown", label: t("arena.viewMarkdown") },
              { value: "json", label: t("arena.viewJson") },
            ]}
          />
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void copyText(bundle.markdown, "md")}
            >
              {copiedKey === "md" ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
              {copiedKey === "md" ? t("common.copied") : t("arena.copyMarkdown")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void copyText(jsonText, "json")}
            >
              {copiedKey === "json" ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
              {copiedKey === "json" ? t("common.copied") : t("arena.copyJson")}
            </Button>
            <Button variant="secondary" size="sm" onClick={handleDownloadSvg}>
              <Download className="h-3.5 w-3.5" />
              {t("arena.downloadSvg")}
            </Button>
            <Button variant="primary" size="sm" onClick={() => void handleDownloadPng()}>
              <Download className="h-3.5 w-3.5" />
              {t("arena.downloadPng")}
            </Button>
          </div>
        </div>

        {view === "visual" && (
          <div className="overflow-auto rounded-2xl border border-[var(--border-subtle)] bg-[#0b101b] p-3">
            <img
              src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(bundle.svg)}`}
              alt={t("arena.scorecardTitle")}
              className="mx-auto h-auto max-w-full rounded-xl"
            />
          </div>
        )}

        {view === "markdown" && (
          <pre className="max-h-[420px] overflow-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-3.5 font-mono text-xs leading-relaxed text-[var(--text-primary)]">
            {bundle.markdown}
          </pre>
        )}

        {view === "json" && (
          <pre className="max-h-[420px] overflow-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-3.5 font-mono text-xs leading-relaxed text-[var(--text-primary)]">
            {jsonText}
          </pre>
        )}
      </div>
    </Modal>
  );
}
