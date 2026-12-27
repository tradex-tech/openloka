import type { ReactNode } from "react";

export interface SegmentedControlOption<T extends string = string> {
  value: T;
  label: ReactNode;
  disabled?: boolean;
}

interface SegmentedControlProps<T extends string = string> {
  value: T;
  options: ReadonlyArray<SegmentedControlOption<T>>;
  onChange: (value: T) => void;
  variant?: "primary" | "subtle";
  size?: "xs" | "sm";
  ariaLabel?: string;
  className?: string;
}

/**
 * Normalized Bento segmented pill switcher with consistent light/dark contrast
 * and accessible pressed state.
 */
export function SegmentedControl<T extends string = string>({
  value,
  options,
  onChange,
  variant = "primary",
  size = "sm",
  ariaLabel,
  className = "",
}: SegmentedControlProps<T>) {
  const containerPad = size === "xs" ? "p-0.5" : "p-1";
  const btnPad =
    size === "xs" ? "px-2.5 py-0.5 text-[11px]" : "px-3.5 py-1.5 text-xs";

  const activeClass =
    variant === "primary"
      ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
      : "bg-[var(--accent-soft)] text-[var(--accent)] ring-1 ring-[var(--accent)]/35 shadow-xs font-semibold";

  const inactiveClass =
    "text-[var(--text-secondary)] hover:text-[var(--text-primary)]";

  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className={`inline-flex items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] ${containerPad} ${className}`}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            aria-pressed={active}
            disabled={opt.disabled}
            onClick={() => onChange(opt.value)}
            className={`inline-flex items-center justify-center rounded-full font-medium whitespace-nowrap transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer ${btnPad} ${
              active ? activeClass : inactiveClass
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}
