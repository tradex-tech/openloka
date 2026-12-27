import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";

export interface SelectPopoverOption {
  value: string;
  label: string;
  description?: string;
  badge?: string;
  dividerBefore?: boolean;
}

interface SelectPopoverProps {
  value: string;
  options: ReadonlyArray<SelectPopoverOption>;
  onChange: (value: string) => void;
  variant?: "pill" | "field";
  placement?: "top" | "bottom";
  align?: "left" | "right";
  disabled?: boolean;
  ariaLabel?: string;
  leadingDot?: boolean;
  triggerLabel?: string;
  className?: string;
  triggerClassName?: string;
  menuWidthClass?: string;
}

/**
 * Reusable dark/light Bento popover select replacing native OS dropdown menus.
 */
export function SelectPopover({
  value,
  options,
  onChange,
  variant = "pill",
  placement,
  align = "left",
  disabled = false,
  ariaLabel,
  leadingDot = false,
  triggerLabel,
  className = "",
  triggerClassName = "",
  menuWidthClass,
}: SelectPopoverProps) {
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (disabled) setOpen(false);
  }, [disabled]);

  useEffect(() => {
    if (!open) return;
    const handleMouseDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", handleMouseDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handleMouseDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

  const active = options.find((opt) => opt.value === value) ?? options[0];
  const displayLabel = triggerLabel ?? active?.label ?? value;
  const resolvedPlacement = placement ?? (variant === "field" ? "bottom" : "top");
  const resolvedMenuWidth =
    menuWidthClass ?? (variant === "field" ? "w-full min-w-[11rem]" : "w-64");
  const positionClass = `${resolvedPlacement === "top" ? "bottom-full mb-2" : "top-full mt-1.5"} ${
    align === "right" ? "right-0" : "left-0"
  }`;

  const containerLayout = variant === "field" ? "relative flex w-full" : "relative inline-flex";
  const triggerBase =
    variant === "field"
      ? "inline-flex w-full items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-left text-sm text-[var(--text-primary)] transition hover:border-[var(--text-muted)]/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50 disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
      : "inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-xs text-[var(--text-primary)] transition hover:bg-[var(--bg-well)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50 disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer";

  return (
    <div ref={containerRef} className={`${containerLayout} ${className}`}>
      <button
        type="button"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`${triggerBase} ${triggerClassName}`}
      >
        <span className="flex min-w-0 items-center gap-1.5">
          {leadingDot && (
            <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500" />
          )}
          <span className="truncate">{displayLabel}</span>
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-[var(--text-muted)] transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open && (
        <div
          role="listbox"
          className={`bento-card absolute ${positionClass} z-50 ${resolvedMenuWidth} max-w-[calc(100vw-2rem)] max-h-72 overflow-y-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 shadow-2xl`}
        >
          {options.map((opt) => {
            const isSelected = opt.value === value;
            return (
              <div key={opt.value}>
                {opt.dividerBefore && (
                  <div className="my-1 h-px bg-[var(--border-subtle)]" />
                )}
                <button
                  type="button"
                  role="option"
                  aria-selected={isSelected}
                  onClick={() => {
                    setOpen(false);
                    onChange(opt.value);
                  }}
                  className={`flex w-full items-start gap-2 rounded-lg px-2.5 py-2 text-left transition cursor-pointer ${
                    isSelected
                      ? "bg-[var(--accent-soft)]/70 text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-xs font-medium text-[var(--text-primary)]">
                        {opt.label}
                      </span>
                      {opt.badge && (
                        <span className="shrink-0 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
                          {opt.badge}
                        </span>
                      )}
                    </div>
                    {opt.description && (
                      <p className="mt-0.5 text-[11px] leading-snug text-[var(--text-muted)]">
                        {opt.description}
                      </p>
                    )}
                  </div>
                  <span className="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center">
                    {isSelected && <Check className="h-3.5 w-3.5 text-[var(--accent)]" />}
                  </span>
                </button>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
