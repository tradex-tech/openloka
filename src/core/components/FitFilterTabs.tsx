import { useTranslation } from "react-i18next";
import type { RemoteFitFilter } from "@/core/types/ipc";

interface FitFilterTabsProps {
  value: RemoteFitFilter;
  onChange: (next: RemoteFitFilter) => void;
}

const OPTIONS: Array<{ value: RemoteFitFilter; labelKey: string }> = [
  { value: "runnable", labelKey: "models.fitFilter.runnable" },
  { value: "fast_smooth", labelKey: "models.fitFilter.fastSmooth" },
  { value: "all", labelKey: "models.fitFilter.all" },
];

export function FitFilterTabs({ value, onChange }: FitFilterTabsProps) {
  const { t } = useTranslation();

  return (
    <div
      role="radiogroup"
      aria-label={t("models.fitFilterLabel")}
      className="inline-flex flex-wrap items-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/70 p-0.5 text-xs"
    >
      {OPTIONS.map((opt) => {
        const active = value === opt.value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => {
              if (value !== opt.value) onChange(opt.value);
            }}
            className={`rounded-[10px] px-2.5 py-1 text-[11px] font-medium transition cursor-pointer ${
              active
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            }`}
          >
            {t(opt.labelKey)}
          </button>
        );
      })}
    </div>
  );
}
