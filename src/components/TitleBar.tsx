import { useEffect, useState } from "react";
import { NavLink } from "react-router-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AudioLines, LayoutGrid, Minus, Square, X } from "lucide-react";
import { bridge } from "@/lib/bridge";
import { cn } from "@/lib/format";
import { Logo } from "@/components/ui/Logo";

const navItems = [
  { to: "/", label: "Record", icon: AudioLines, end: true },
  { to: "/library", label: "Library", icon: LayoutGrid, end: false },
];

export function TitleBar() {
  const isTauri = bridge.kind === "tauri";
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauri) return;
    const win = getCurrentWindow();
    let cancelled = false;
    const sync = async () => {
      try {
        const value = await win.isMaximized();
        if (!cancelled) setMaximized(value);
      } catch {
        /* window state is cosmetic */
      }
    };
    void sync();
    const unlisten = win.onResized(() => void sync());
    return () => {
      cancelled = true;
      void unlisten.then((off) => off());
    };
  }, [isTauri]);

  const minimize = () => {
    if (isTauri) void getCurrentWindow().minimize();
  };
  const toggleMaximize = () => {
    if (isTauri) void getCurrentWindow().toggleMaximize();
  };
  const close = () => {
    if (isTauri) void getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      className="drag-region absolute inset-x-0 top-0 z-50 flex h-11 items-center justify-between gap-4 px-4 select-none sm:px-5"
    >
      <div
        data-tauri-drag-region
        className="pointer-events-none flex min-w-0 flex-1 items-center gap-2.5"
      >
        <Logo className="h-7 w-7" />
        <div className="flex items-baseline gap-2">
          <span className="text-[15px] font-semibold tracking-[-0.02em] text-cream-50">
            Sonder Tide
          </span>
          <span className="micro-label hidden text-[9px] text-cream-100/40 sm:inline">
            Local studio
          </span>
        </div>
      </div>

      <nav
        aria-label="Primary"
        className="glass-pill no-drag pointer-events-auto flex items-center gap-0.5 rounded-full p-1"
      >
        {navItems.map(({ to, label, icon: Icon, end }) => (
          <NavLink
            key={to}
            to={to}
            end={end}
            className={({ isActive }) =>
              cn(
                "focus-ring inline-flex h-7 items-center gap-1.5 rounded-full px-3 text-[12.5px] font-medium tracking-[-0.005em] transition-colors duration-200",
                isActive
                  ? "bg-cream-50 text-ink-900 shadow-[0_4px_12px_rgba(0,0,0,0.25)]"
                  : "text-cream-100/65 hover:bg-white/[0.06] hover:text-cream-50",
              )
            }
          >
            <Icon size={13} strokeWidth={2.1} />
            {label}
          </NavLink>
        ))}
      </nav>

      <div className="flex min-w-0 flex-1 items-center justify-end gap-2">
        {isTauri ? (
          <>
            <span className="micro-label mr-2 hidden text-[9px] text-cream-100/40 lg:inline">
              Private by default
            </span>
            <div className="no-drag flex items-center gap-0.5">
              <button
                type="button"
                className="icon-button h-8 w-8"
                onClick={minimize}
                aria-label="Minimize window"
              >
                <Minus size={15} />
              </button>
              <button
                type="button"
                className="icon-button h-8 w-8"
                onClick={toggleMaximize}
                aria-label={maximized ? "Restore window" : "Maximize window"}
              >
                <Square size={11.5} strokeWidth={2.2} />
              </button>
              <button
                type="button"
                className="icon-button h-8 w-8 hover:bg-coral-500/25 hover:text-coral-400"
                onClick={close}
                aria-label="Close window"
              >
                <X size={15} />
              </button>
            </div>
          </>
        ) : (
          <span className="rounded-full border border-cream-100/12 bg-ink-950/25 px-3 py-1 text-[10px] font-medium tracking-[0.02em] text-cream-100/55">
            Browser preview · generated sources
          </span>
        )}
      </div>
    </header>
  );
}
