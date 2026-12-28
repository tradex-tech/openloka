import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ChevronDown,
  Copy,
  Minus,
  Moon,
  PanelLeft,
  PanelLeftClose,
  Settings,
  Square,
  Sun,
  X,
} from "lucide-react";
import { OpenLoomLogo } from "@/core/components/OpenLoomLogo";
import { APP_VERSION } from "@/core/version";
import { OomFallbackToast } from "@/features/runtime/OomFallbackToast";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { useAppStore } from "@/features/settings/useAppStore";
import { PRIMARY_NAV_ITEMS, type NavId } from "./navRegistry";

interface AppLayoutProps {
  activeNav: NavId;
  onSelectNav: (id: NavId) => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onOpenLauncher: () => void;
  children: ReactNode;
}

const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function AppLayout({
  activeNav,
  onSelectNav,
  sidebarOpen,
  onToggleSidebar,
  onOpenLauncher,
  children,
}: AppLayoutProps) {
  const { t } = useTranslation();
  const theme = useAppStore((s) => s.theme);
  const setTheme = useAppStore((s) => s.setTheme);
  const runtimeStatus = useRuntimeStore((s) => s.status);
  const studioStatus = useRuntimeStore((s) => s.studioStatus);
  const refreshStudioStatus = useRuntimeStore((s) => s.refreshStudioStatus);
  const unloadStudioRuntime = useRuntimeStore((s) => s.unloadStudioRuntime);
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    if (!studioStatus.active || !isTauri()) return undefined;
    const id = window.setInterval(() => {
      void refreshStudioStatus();
    }, 10_000);
    return () => window.clearInterval(id);
  }, [studioStatus.active, refreshStudioStatus]);

  useEffect(() => {
    if (!isTauri()) return undefined;
    const appWindow = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void appWindow
      .isMaximized()
      .then((max) => {
        if (!disposed) setIsMaximized(max);
      })
      .catch(() => {
        // ignore outside Tauri window context
      });

    void appWindow
      .onResized(async () => {
        try {
          const max = await appWindow.isMaximized();
          if (!disposed) setIsMaximized(max);
        } catch {
          // ignore
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // ignore
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleMinimize = () => {
    if (!isTauri()) return;
    void getCurrentWindow().minimize();
  };

  const handleToggleMaximize = () => {
    if (!isTauri()) return;
    void getCurrentWindow().toggleMaximize();
  };

  const handleCloseWindow = () => {
    if (!isTauri()) return;
    void getCurrentWindow().close();
  };

  const isCurrentlyDark =
    theme === "dark" ||
    (theme === "system" &&
      typeof document !== "undefined" &&
      document.documentElement.classList.contains("dark"));

  const toggleTheme = () => {
    void setTheme(isCurrentlyDark ? "light" : "dark");
  };

  const ThemeIcon = isCurrentlyDark ? Sun : Moon;
  const themeTooltip = isCurrentlyDark ? t("shell.switchToLight") : t("shell.switchToDark");
  const isRunning = runtimeStatus.state === "running";
  const isBusy =
    runtimeStatus.state === "starting" || runtimeStatus.state === "falling_back";
  const isStudioResident = !isRunning && !isBusy && studioStatus.active;

  const statusDotClass = isRunning
    ? "bg-emerald-500"
    : isBusy || studioStatus.busy
      ? "bg-amber-500 animate-pulse"
      : isStudioResident
        ? "bg-sky-500"
        : runtimeStatus.state === "error"
          ? "bg-red-500"
          : "bg-slate-400";

  const activePillText = isRunning || isBusy
    ? `LLM · ${runtimeStatus.activeModelName ?? t(`planner.state.${runtimeStatus.state}`)}`
    : isStudioResident
      ? `Studio · ${studioStatus.modelName ?? "sd-server"}`
      : t(`planner.state.${runtimeStatus.state}`);

  const studioIdleHint =
    isStudioResident && studioStatus.idleSecondsRemaining !== null
      ? t("shell.studioIdleTooltip", {
          mins: Math.floor(Number(studioStatus.idleSecondsRemaining) / 60),
          secs: String(Number(studioStatus.idleSecondsRemaining) % 60).padStart(2, "0"),
        })
      : t("shell.openRuntimeDrawer");

  return (
    <div
      className={`flex h-screen flex-col overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)] ${
        isMaximized ? "" : "border border-[var(--border-subtle)]"
      }`}
    >
      {/* Unified 48px Frameless Custom Titlebar */}
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 select-none items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] pl-3"
      >
        {/* Left: Chat sidebar toggle + Brand (single occurrence in window) */}
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-2">
          {(activeNav === "chat" || activeNav === "studio" || activeNav === "benchmark") && (
            <button
              type="button"
              onClick={onToggleSidebar}
              title={`${t("shell.toggleSidebar")} (Ctrl+B)`}
              aria-label={t("shell.toggleSidebar")}
              className="rounded-full p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {sidebarOpen ? (
                <PanelLeftClose className="h-4 w-4" />
              ) : (
                <PanelLeft className="h-4 w-4" />
              )}
            </button>
          )}
          <button
            type="button"
            onClick={() => onSelectNav("chat")}
            className="flex items-center gap-2 text-left cursor-pointer"
          >
            <OpenLoomLogo className="h-6 w-6 shrink-0" />
            <span className="text-sm font-semibold tracking-tight text-[var(--text-primary)]">
              {t("app.name")}
            </span>
            <span className="hidden rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1.5 py-0.5 text-[10px] font-medium tabular-nums text-[var(--text-muted)] sm:inline-flex">
              v{APP_VERSION}
            </span>
          </button>
        </div>

        {/* Center: Recessed Pill Tabs (surrounded by drag region) */}
        <div data-tauri-drag-region className="flex flex-1 items-center justify-center px-2">
          <nav
            aria-label={t("app.name")}
            className="flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5"
          >
            {PRIMARY_NAV_ITEMS.map(({ id, labelKey, icon: Icon }) => {
              const active = activeNav === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onSelectNav(id)}
                  className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                    active
                      ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span className="hidden sm:inline">{t(labelKey)}</span>
                </button>
              );
            })}
          </nav>
        </div>

        {/* Right: Active Model Pill + Theme + Settings + Native-Feel Window Controls */}
        <div data-tauri-drag-region className="flex h-full shrink-0 items-center">
          <div data-tauri-drag-region className="flex items-center gap-1 pr-1.5">
            <div
              className={`inline-flex max-w-[240px] items-center rounded-full border text-xs font-medium whitespace-nowrap transition ${
                isRunning
                  ? "border-emerald-500/30 bg-emerald-500/10 text-[var(--text-primary)]"
                  : isStudioResident
                    ? "border-sky-500/30 bg-sky-500/10 text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)]"
              }`}
            >
              <button
                type="button"
                onClick={onOpenLauncher}
                title={isStudioResident ? studioIdleHint : t("shell.openRuntimeDrawer")}
                className="inline-flex min-w-0 items-center gap-2 rounded-full px-2.5 py-1 hover:opacity-85 cursor-pointer"
              >
                <span className={`h-2 w-2 shrink-0 rounded-full ${statusDotClass}`} />
                <span className="truncate">{activePillText}</span>
                {!isStudioResident && <ChevronDown className="h-3 w-3 shrink-0 opacity-70" />}
              </button>
              {isStudioResident && !studioStatus.busy && (
                <button
                  type="button"
                  onClick={() => void unloadStudioRuntime()}
                  title={t("shell.releaseGpu")}
                  aria-label={t("shell.releaseGpu")}
                  className="mr-1 rounded-full p-0.5 text-[var(--text-secondary)] transition hover:bg-red-500/15 hover:text-red-500 cursor-pointer"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>

            <button
              type="button"
              onClick={toggleTheme}
              title={themeTooltip}
              aria-label={themeTooltip}
              className="rounded-full p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <ThemeIcon className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={() => onSelectNav("settings")}
              title={t("nav.settings")}
              aria-label={t("nav.settings")}
              className={`rounded-full p-1.5 transition cursor-pointer ${
                activeNav === "settings"
                  ? "bg-[var(--cta)] text-[var(--on-cta)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
              }`}
            >
              <Settings className="h-4 w-4" />
            </button>
          </div>

          {/* Hairline divider + flush Windows controls */}
          <span aria-hidden="true" className="mx-1 h-5 w-px bg-[var(--border-subtle)]" />

          <div className="flex h-full items-stretch">
            <button
              type="button"
              onClick={handleMinimize}
              title={t("shell.minimize")}
              aria-label={t("shell.minimize")}
              className="inline-flex w-11 items-center justify-center text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={handleToggleMaximize}
              title={isMaximized ? t("shell.restore") : t("shell.maximize")}
              aria-label={isMaximized ? t("shell.restore") : t("shell.maximize")}
              className="inline-flex w-11 items-center justify-center text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {isMaximized ? (
                <Copy className="h-3 w-3 rotate-90" />
              ) : (
                <Square className="h-3 w-3" />
              )}
            </button>
            <button
              type="button"
              onClick={handleCloseWindow}
              title={t("shell.closeWindow")}
              aria-label={t("shell.closeWindow")}
              className="inline-flex w-11 items-center justify-center text-[var(--text-secondary)] transition hover:bg-red-500 hover:text-white cursor-pointer"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </header>

      {/* Main content area: fills exact remaining height beneath the 48px unified titlebar */}
      {activeNav === "chat" || activeNav === "studio" ? (
        <main className="min-h-0 flex-1 overflow-hidden">{children}</main>
      ) : (
        <main className="min-h-0 flex-1 overflow-y-auto px-5 py-5 lg:px-7">
          {children}
        </main>
      )}

      <OomFallbackToast />
    </div>
  );
}
