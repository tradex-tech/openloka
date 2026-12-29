import type { KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Send, SlidersHorizontal, Square, Wand2 } from "lucide-react";
import { SegmentedControl } from "@/core/components/SegmentedControl";
import { SelectPopover, type SelectPopoverOption } from "@/core/components/SelectPopover";
import type { StudioModelCapability } from "@/core/types/ipc";

const INPAINT_STRENGTH_PRESETS = [
  { key: "std", value: 0.85 },
  { key: "strong", value: 0.9 },
  { key: "full", value: 0.95 },
] as const;

export function MainPromptTextarea({
  prompt,
  busy,
  placeholder,
  onChangePrompt,
  onKeyDown,
}: {
  prompt: string;
  busy: boolean;
  placeholder: string;
  onChangePrompt: (v: string) => void;
  onKeyDown: (e: KeyboardEvent<HTMLTextAreaElement>) => void;
}) {
  return (
    <textarea
      rows={2}
      value={prompt}
      disabled={busy}
      onChange={(e) => onChangePrompt(e.target.value)}
      onKeyDown={onKeyDown}
      placeholder={placeholder}
      className="w-full resize-none bg-transparent px-1 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none disabled:cursor-not-allowed disabled:opacity-60"
    />
  );
}

export function AnnotatePromptCard({
  prompt,
  busy,
  hasMask,
  annotateMode,
  replacementText,
  preserveTextStyle,
  inpaintDenoiseStrength,
  paramsOpen,
  canSubmit,
  activeCap,
  hasModels,
  selectedValue,
  selectedModelLabel,
  modelPopoverOptions,
  onChangeAnnotateMode,
  onChangeReplacementText,
  onChangePreserveTextStyle,
  onChangePrompt,
  onKeyDown,
  onSetInpaintDenoiseStrength,
  onEraseObject,
  onSelectModelValue,
  onOpenImageModels,
  onToggleParams,
  onCancel,
  onSubmitEffective,
}: {
  prompt: string;
  busy: boolean;
  hasMask: boolean;
  annotateMode: "inpaint" | "text_replace";
  replacementText: string;
  preserveTextStyle: boolean;
  inpaintDenoiseStrength: number;
  paramsOpen: boolean;
  canSubmit: boolean;
  activeCap: StudioModelCapability;
  hasModels: boolean;
  selectedValue: string;
  selectedModelLabel: string;
  modelPopoverOptions: SelectPopoverOption[];
  onChangeAnnotateMode: (mode: "inpaint" | "text_replace") => void;
  onChangeReplacementText: (text: string) => void;
  onChangePreserveTextStyle: (preserve: boolean) => void;
  onChangePrompt: (v: string) => void;
  onKeyDown: (e: KeyboardEvent<HTMLTextAreaElement>) => void;
  onSetInpaintDenoiseStrength: (v: number) => void;
  onEraseObject: () => void;
  onSelectModelValue: (val: string) => void;
  onOpenImageModels: () => void;
  onToggleParams: () => void;
  onCancel: () => void;
  onSubmitEffective: () => void;
}) {
  const { t } = useTranslation();
  const isTextReplaceMode = annotateMode === "text_replace";
  const nearestInpaintStrength = INPAINT_STRENGTH_PRESETS.reduce((best, cur) =>
    Math.abs(cur.value - inpaintDenoiseStrength) < Math.abs(best.value - inpaintDenoiseStrength)
      ? cur
      : best,
  ).value;

  return (
    <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2.5 text-[11px]">
          <SegmentedControl<"inpaint" | "text_replace">
            value={annotateMode}
            onChange={onChangeAnnotateMode}
            options={[
              { value: "inpaint", label: t("studio.annotateBar.modeInpaint") },
              { value: "text_replace", label: t("studio.textReplace.modeTab") },
            ]}
          />
          <span
            className={`h-2 w-2 rounded-full ${
              hasMask ? "bg-emerald-500" : "bg-[var(--text-muted)]/60"
            }`}
          />
          <span
            className={
              hasMask ? "font-medium text-[var(--text-primary)]" : "text-[var(--text-muted)]"
            }
          >
            {hasMask ? t("studio.annotateBar.maskReady") : t("studio.annotateBar.paintFirst")}
          </span>
        </div>
        {!isTextReplaceMode && (
          <div className="flex items-center gap-1 text-[11px]">
            <span className="mr-1 text-[var(--text-muted)]">
              {t("studio.annotateBar.strength")}
            </span>
            {INPAINT_STRENGTH_PRESETS.map((p) => (
              <button
                key={p.key}
                type="button"
                disabled={busy}
                onClick={() => onSetInpaintDenoiseStrength(p.value)}
                className={`rounded-full border px-2 py-0.5 tabular-nums transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
                  nearestInpaintStrength === p.value
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] font-medium text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t(`studio.annotateBar.${p.key}`)}
              </button>
            ))}
          </div>
        )}
      </div>

      {isTextReplaceMode ? (
        <div className="space-y-1.5 px-1 py-0.5">
          <input
            type="text"
            value={replacementText}
            disabled={busy}
            onChange={(e) => onChangeReplacementText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                if (!busy && canSubmit) onSubmitEffective();
              }
            }}
            placeholder={t("studio.textReplace.placeholder")}
            className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--accent)] focus:outline-none disabled:opacity-60"
          />
          <label className="inline-flex items-center gap-2 text-[11px] text-[var(--text-secondary)] cursor-pointer">
            <input
              type="checkbox"
              checked={preserveTextStyle}
              disabled={busy}
              onChange={(e) => onChangePreserveTextStyle(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            <span>{t("studio.textReplace.preserveStyle")}</span>
          </label>
        </div>
      ) : (
        <MainPromptTextarea
          prompt={prompt}
          busy={busy}
          placeholder={t("studio.annotateBar.placeholder")}
          onChangePrompt={onChangePrompt}
          onKeyDown={onKeyDown}
        />
      )}

      <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={!hasMask || busy}
            onClick={onEraseObject}
            className="inline-flex items-center gap-1.5 rounded-full border border-[var(--accent)]/50 bg-[var(--accent-soft)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--accent)] hover:text-white disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
          >
            <Wand2 className="h-3.5 w-3.5" />
            <span>{t("studio.annotateBar.eraseAction")}</span>
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {hasModels && (
            <SelectPopover
              value={selectedValue}
              options={modelPopoverOptions}
              placement="top"
              align="right"
              disabled={busy}
              leadingDot
              ariaLabel={t("studio.models.domainImage")}
              triggerLabel={selectedModelLabel}
              triggerClassName="max-w-[260px] font-medium"
              menuWidthClass="w-80"
              onChange={onSelectModelValue}
            />
          )}

          <button
            type="button"
            disabled={busy}
            onClick={onToggleParams}
            className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-1 text-xs transition disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer ${
              paramsOpen
                ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:bg-[var(--bg-well)]"
            }`}
          >
            <SlidersHorizontal className="h-3 w-3" />
            <span>{t("studio.advancedParams")}</span>
          </button>

          {busy ? (
            <button
              type="button"
              onClick={onCancel}
              aria-label={t("studio.job.cancel")}
              className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-red-500 text-white transition hover:bg-red-600 cursor-pointer"
            >
              <Square className="h-3 w-3 fill-current" />
            </button>
          ) : (
            <button
              type="button"
              disabled={!canSubmit || busy}
              onClick={onSubmitEffective}
              className="inline-flex items-center gap-1.5 rounded-full bg-[var(--cta)] px-3.5 py-1.5 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
            >
              <Send className="h-3.5 w-3.5" />
              <span>
                {isTextReplaceMode
                  ? t("studio.textReplace.applyAction")
                  : t("studio.annotateBar.inpaintAction")}
              </span>
            </button>
          )}
        </div>
      </div>

      {activeCap === "t2i" && hasModels && (
        <p className="mt-2 px-1 text-[11px] text-[var(--text-muted)]">
          {t("studio.annotateBar.t2iNote")}{" "}
          <button
            type="button"
            onClick={onOpenImageModels}
            className="font-medium text-[var(--accent)] underline underline-offset-2 transition hover:opacity-80 cursor-pointer"
          >
            {t("studio.models.downloadEditCta")}
          </button>
        </p>
      )}
    </div>
  );
}
