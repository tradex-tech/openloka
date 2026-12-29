import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { IdCard, LayoutGrid, Pipette, RotateCcw, Scissors, ShieldCheck, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { SelectPopover } from "@/core/components/SelectPopover";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { IdPhotoPresetSpec, IdPhotoRequest, StudioAsset } from "@/core/types/ipc";
import { CHECKERBOARD_STYLE, isTauriRuntime } from "./studioUtils";

export type CutoutPanelTab = "cutout" | "id_photo";

interface CutoutIdPhotoSidePanelProps {
  asset: StudioAsset;
  busy: boolean;
  cutoutBg: string;
  initialTab?: CutoutPanelTab;
  onChangeCutoutBg: (bg: string) => void;
  onRemoveBackground: () => void;
  onGenerateIdPhoto: (request: IdPhotoRequest) => void;
  onExportIdPhotoSheet: (request: IdPhotoRequest) => void;
  onClose: () => void;
}

const FALLBACK_PRESETS: ReadonlyArray<IdPhotoPresetSpec> = [
  {
    id: "tw_2inch_head",
    widthMm: 35,
    heightMm: 45,
    widthPx: 413,
    heightPx: 531,
    dpi: 300,
    topMarginRatio: 0.1,
    headFillRatio: 0.9,
    sheetCols: 4,
    sheetRows: 2,
    sheetCount: 8,
  },
  {
    id: "tw_2inch_half",
    widthMm: 42,
    heightMm: 47,
    widthPx: 496,
    heightPx: 555,
    dpi: 300,
    topMarginRatio: 0.11,
    headFillRatio: 0.89,
    sheetCols: 3,
    sheetRows: 2,
    sheetCount: 6,
  },
  {
    id: "tw_1inch",
    widthMm: 28,
    heightMm: 35,
    widthPx: 331,
    heightPx: 413,
    dpi: 300,
    topMarginRatio: 0.1,
    headFillRatio: 0.9,
    sheetCols: 3,
    sheetRows: 4,
    sheetCount: 12,
  },
  {
    id: "us_visa",
    widthMm: 51,
    heightMm: 51,
    widthPx: 602,
    heightPx: 602,
    dpi: 300,
    topMarginRatio: 0.11,
    headFillRatio: 0.89,
    sheetCols: 2,
    sheetRows: 1,
    sheetCount: 2,
  },
  {
    id: "resume",
    widthMm: 35,
    heightMm: 45,
    widthPx: 413,
    heightPx: 531,
    dpi: 300,
    topMarginRatio: 0.14,
    headFillRatio: 0.86,
    sheetCols: 4,
    sheetRows: 2,
    sheetCount: 8,
  },
];

const ID_PHOTO_BG_SWATCHES = [
  { hex: "#FFFFFF", labelKey: "studio.idPhoto.colors.white" },
  { hex: "#438EDB", labelKey: "studio.idPhoto.colors.lightBlue" },
  { hex: "#2563EB", labelKey: "studio.idPhoto.colors.blue" },
  { hex: "#DC2626", labelKey: "studio.idPhoto.colors.red" },
  { hex: "#E2E8F0", labelKey: "studio.idPhoto.colors.gray" },
] as const;

const CUTOUT_PREVIEW_SWATCHES = ["checkerboard", "#FFFFFF", "#111318", "#2563EB"];

function resolveInitialTab(propTab?: CutoutPanelTab): CutoutPanelTab {
  if (propTab) return propTab;
  if (typeof window !== "undefined") {
    const params = new URLSearchParams(window.location.search);
    if (params.get("idPhotoTab") === "id_photo" || params.get("state") === "id_photo") {
      return "id_photo";
    }
  }
  return "cutout";
}

export function CutoutIdPhotoSidePanel({
  asset,
  busy,
  cutoutBg,
  initialTab,
  onChangeCutoutBg,
  onRemoveBackground,
  onGenerateIdPhoto,
  onExportIdPhotoSheet,
  onClose,
}: CutoutIdPhotoSidePanelProps) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<CutoutPanelTab>(() => resolveInitialTab(initialTab));
  const [presets, setPresets] = useState<ReadonlyArray<IdPhotoPresetSpec>>(FALLBACK_PRESETS);
  const [presetId, setPresetId] = useState<string>("tw_2inch_head");
  const [bgHex, setBgHex] = useState<string>("#FFFFFF");
  const [zoom, setZoom] = useState<number>(1.0);
  const [offsetY, setOffsetY] = useState<number>(0);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    void tauriClient
      .studioListIdPhotoPresets()
      .then((list) => {
        if (active && list.length > 0) {
          setPresets(list);
        }
      })
      .catch(() => {
        // Keep built-in fallback list matching openloka-core.
      });
    return () => {
      active = false;
    };
  }, []);

  const currentPreset = presets.find((p) => p.id === presetId) ?? presets[0];
  const presetOptions = presets.map((p) => ({
    value: p.id,
    label: t(`studio.idPhoto.presets.${p.id}`),
    description: `${p.widthMm}x${p.heightMm} mm · ${p.widthPx}x${p.heightPx} px`,
  }));

  const buildRequest = (): IdPhotoRequest => ({
    presetId: currentPreset.id,
    bgHex,
    zoom,
    offsetX: 0,
    offsetY,
    skipBgRemove: false,
  });

  const isCutout = asset.operation === "bg_remove";

  const isPresetHex = ID_PHOTO_BG_SWATCHES.some((sw) => sw.hex === bgHex.toUpperCase());

  return (
    <aside className="bento-card flex w-[228px] shrink-0 self-center flex-col gap-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-xs">
      <div className="flex items-center justify-between">
        <span className="text-xs font-semibold text-[var(--text-primary)]">
          {t("studio.tools.cutoutAndIdPhoto")}
        </span>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-full p-0.5 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <SegmentedControl<CutoutPanelTab>
        value={tab}
        onChange={setTab}
        variant="subtle"
        size="xs"
        ariaLabel={t("studio.tools.cutoutAndIdPhoto")}
        className="w-full justify-between"
        options={[
          { value: "cutout", label: t("studio.idPhoto.tabCutout") },
          { value: "id_photo", label: t("studio.idPhoto.tabIdPhoto") },
        ]}
      />

      {tab === "cutout" ? (
        <div className="flex flex-col gap-2.5">
          <p className="text-[11px] leading-relaxed text-[var(--text-secondary)]">
            {t("studio.idPhoto.cutoutHint")}
          </p>

          <Button
            variant="primary"
            size="sm"
            disabled={busy}
            onClick={onRemoveBackground}
            className="w-full justify-center"
          >
            <Scissors className="h-3.5 w-3.5" />
            <span>{t("studio.idPhoto.cutoutAction")}</span>
          </Button>

          {isCutout && (
            <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
              <span className="text-[11px] font-medium text-[var(--text-muted)]">
                {t("studio.compare.customBg")}
              </span>
              <div className="flex items-center gap-2">
                {CUTOUT_PREVIEW_SWATCHES.map((sw) => (
                  <button
                    key={sw}
                    type="button"
                    onClick={() => onChangeCutoutBg(sw)}
                    style={sw === "checkerboard" ? CHECKERBOARD_STYLE : { backgroundColor: sw }}
                    className={`h-5 w-5 rounded-full border cursor-pointer ${
                      cutoutBg === sw
                        ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/35"
                        : "border-[var(--border-subtle)]"
                    }`}
                  />
                ))}
                <label
                  title={t("studio.compare.customBg")}
                  className="relative flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--accent)]"
                >
                  <Pipette className="h-3 w-3" />
                  <input
                    type="color"
                    aria-label={t("studio.compare.customBg")}
                    value={cutoutBg.startsWith("#") ? cutoutBg : "#ffffff"}
                    onChange={(e) => onChangeCutoutBg(e.target.value)}
                    className="sr-only"
                  />
                </label>
              </div>
            </div>
          )}
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          <div className="space-y-1">
            <span className="text-[10px] font-medium text-[var(--text-muted)]">
              {t("studio.idPhoto.presetLabel")}
            </span>
            <SelectPopover
              variant="field"
              placement="bottom"
              align="left"
              disabled={busy}
              ariaLabel={t("studio.idPhoto.presetLabel")}
              value={presetId}
              options={presetOptions}
              onChange={setPresetId}
              menuWidthClass="w-full"
              triggerClassName="px-2.5 py-1 text-xs rounded-lg"
            />
          </div>

          <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-[10px] space-y-0.5">
            <div className="flex items-center justify-between text-[var(--text-primary)] font-medium tabular-nums">
              <span>{currentPreset.widthPx} x {currentPreset.heightPx} px</span>
              <span className="text-[var(--text-muted)]">{currentPreset.dpi} DPI</span>
            </div>
            <div className="text-[var(--text-muted)] tabular-nums">
              {t("studio.idPhoto.sheetMeta", {
                count: currentPreset.sheetCount,
                cols: currentPreset.sheetCols,
                rows: currentPreset.sheetRows,
              })}
            </div>
          </div>

          <div className="space-y-1">
            <span className="text-[10px] font-medium text-[var(--text-muted)]">
              {t("studio.idPhoto.bgLabel")}
            </span>
            <div className="flex items-center justify-between gap-1">
              {ID_PHOTO_BG_SWATCHES.map((sw) => {
                const active = bgHex.toUpperCase() === sw.hex;
                return (
                  <button
                    key={sw.hex}
                    type="button"
                    disabled={busy}
                    title={t(sw.labelKey)}
                    aria-label={t(sw.labelKey)}
                    aria-pressed={active}
                    onClick={() => setBgHex(sw.hex)}
                    style={{ backgroundColor: sw.hex }}
                    className={`h-5 w-5 rounded-full border transition cursor-pointer disabled:opacity-40 ${
                      active
                        ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/40 scale-105"
                        : "border-[var(--border-subtle)] hover:scale-105"
                    }`}
                  />
                );
              })}
              <label
                title={t("studio.idPhoto.bgCustom")}
                style={!isPresetHex ? { backgroundColor: bgHex } : undefined}
                className={`relative flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full border transition ${
                  !isPresetHex
                    ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/40 text-white"
                    : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--accent)]"
                }`}
              >
                <Pipette className="h-3 w-3" />
                <input
                  type="color"
                  disabled={busy}
                  aria-label={t("studio.idPhoto.bgCustom")}
                  value={bgHex}
                  onChange={(e) => setBgHex(e.target.value.toUpperCase())}
                  className="sr-only"
                />
              </label>
            </div>
          </div>

          <div className="space-y-1 border-t border-[var(--border-subtle)] pt-1.5">
            <div className="flex items-center justify-between">
              <span className="text-[10px] font-medium text-[var(--text-muted)]">
                {t("studio.idPhoto.framing")}
              </span>
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setZoom(1.0);
                  setOffsetY(0);
                }}
                title={t("studio.idPhoto.resetFraming")}
                className="inline-flex items-center gap-0.5 rounded px-1 py-0.5 text-[10px] text-[var(--text-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <RotateCcw className="h-2.5 w-2.5" />
                <span>{t("studio.idPhoto.resetFraming")}</span>
              </button>
            </div>

            <label className="block space-y-0.5">
              <div className="flex items-center justify-between text-[10px] tabular-nums">
                <span className="text-[var(--text-secondary)]">{t("studio.idPhoto.zoom")}</span>
                <span className="text-[var(--text-primary)]">{zoom.toFixed(2)}x</span>
              </div>
              <input
                type="range"
                min={0.7}
                max={1.5}
                step={0.05}
                disabled={busy}
                value={zoom}
                onChange={(e) => setZoom(Number(e.target.value))}
                className="h-3.5 w-full accent-[var(--accent)] cursor-pointer"
              />
            </label>

            <label className="block space-y-0.5">
              <div className="flex items-center justify-between text-[10px] tabular-nums">
                <span className="text-[var(--text-secondary)]">{t("studio.idPhoto.offsetY")}</span>
                <span className="text-[var(--text-primary)]">
                  {offsetY > 0 ? `+${Math.round(offsetY * 100)}%` : `${Math.round(offsetY * 100)}%`}
                </span>
              </div>
              <input
                type="range"
                min={-0.25}
                max={0.25}
                step={0.01}
                disabled={busy}
                value={offsetY}
                onChange={(e) => setOffsetY(Number(e.target.value))}
                className="h-3.5 w-full accent-[var(--accent)] cursor-pointer"
              />
            </label>
          </div>

          <div className="flex flex-col gap-1.5 pt-0.5">
            <Button
              variant="primary"
              size="sm"
              disabled={busy}
              onClick={() => onGenerateIdPhoto(buildRequest())}
              className="w-full justify-center py-1.5 text-xs"
            >
              <IdCard className="h-3.5 w-3.5" />
              <span>{t("studio.idPhoto.generateSingle")}</span>
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              onClick={() => onExportIdPhotoSheet(buildRequest())}
              className="w-full justify-center py-1.5 text-xs"
            >
              <LayoutGrid className="h-3.5 w-3.5" />
              <span>{t("studio.idPhoto.exportSheet")}</span>
            </Button>
          </div>
        </div>
      )}

      <div className="flex items-start gap-1.5 border-t border-[var(--border-subtle)] pt-1.5 text-[10px] leading-snug text-[var(--text-muted)]">
        <ShieldCheck className="mt-0.5 h-3 w-3 shrink-0 text-emerald-500" />
        <span>{t("studio.idPhoto.privacyNote")}</span>
      </div>
    </aside>
  );
}
