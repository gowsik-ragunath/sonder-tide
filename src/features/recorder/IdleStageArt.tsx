import { LoaderCircle, Waves } from "lucide-react";
import { cn, formatElapsed } from "@/lib/format";

interface IdleStageArtProps {
  loading: boolean;
  loadingLabel: string;
  /** Detail line under the headline; changes with device discovery. */
  hint?: string;
}

/**
 * The standby face of the stage. It borrows the reference clip's mood without
 * using its imagery: a deep-green tide horizon, stacked glass cards, and one
 * calm sentence. Colors come from the 09251C / A55704 / F3D2AF / F8EADC
 * palette, with burnt orange kept to a faint warm glow and tiny accents.
 */
export function IdleStageArt({ loading, loadingLabel, hint }: IdleStageArtProps) {
  return (
    <div className="absolute inset-0 overflow-hidden bg-[linear-gradient(135deg,#03110c_0%,#09251c_46%,#0c2c21_80%,#113a2c_100%)]">
      {/* soft light pools: peach mist top-left, only a faint burnt-orange warmth bottom-right */}
      <div className="drift-a pointer-events-none absolute -left-[12%] -top-[28%] h-[74%] w-[54%] rounded-full bg-[radial-gradient(closest-side,rgba(243,210,175,0.22),rgba(243,210,175,0))] blur-2xl" />
      <div className="drift-b pointer-events-none absolute -bottom-[34%] -right-[10%] h-[64%] w-[44%] rounded-full bg-[radial-gradient(closest-side,rgba(165,87,4,0.30),rgba(165,87,4,0))] blur-2xl" />

      {/* tide rings, anchored bottom-left */}
      <svg
        viewBox="0 0 1280 720"
        className="pointer-events-none absolute inset-0 h-full w-full"
        preserveAspectRatio="xMidYMid slice"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="idle-ring" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#F8EADC" stopOpacity="0.44" />
            <stop offset="0.55" stopColor="#F3D2AF" stopOpacity="0.18" />
            <stop offset="1" stopColor="#F8EADC" stopOpacity="0.02" />
          </linearGradient>
          <linearGradient id="idle-wave" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0" stopColor="#F8EADC" stopOpacity="0.04" />
            <stop offset="0.45" stopColor="#F3D2AF" stopOpacity="0.34" />
            <stop offset="1" stopColor="#F8EADC" stopOpacity="0.03" />
          </linearGradient>
        </defs>
        {[210, 310, 410, 510, 610, 710, 810, 910].map((r, index) => (
          <circle
            key={r}
            cx="170"
            cy="705"
            r={r}
            fill="none"
            stroke="url(#idle-ring)"
            strokeWidth={index % 2 === 0 ? 1.7 : 1.1}
            opacity={1 - index * 0.095}
          />
        ))}
        <path
          d="M-40 566 C 160 512, 300 606, 500 562 S 860 500, 1320 560"
          fill="none"
          stroke="url(#idle-wave)"
          strokeWidth="2.2"
        />
        <path
          d="M-40 612 C 190 558, 330 652, 560 606 S 920 552, 1320 604"
          fill="none"
          stroke="url(#idle-wave)"
          strokeWidth="1.5"
          opacity="0.65"
        />
      </svg>

      {/* floating glass cards on the right, echoing the reference deck */}
      <div className="pointer-events-none absolute right-[5%] top-1/2 hidden h-[58%] w-[24%] -translate-y-1/2 sm:block">
        <div className="absolute inset-x-[12%] top-[2%] h-[88%] rotate-[7deg] rounded-[26px] border border-cream-50/[0.1] bg-cream-50/[0.05] shadow-[0_26px_48px_-24px_rgba(1,8,5,0.6)] backdrop-blur-[2px]" />
        <div className="absolute inset-x-[3%] top-[8%] h-[84%] -rotate-[4deg] rounded-[26px] border border-cream-50/[0.12] bg-[linear-gradient(160deg,rgba(243,210,175,0.22),rgba(9,37,28,0.52))] shadow-[0_28px_54px_-24px_rgba(1,8,5,0.7)] backdrop-blur-[3px]">
          <div className="absolute left-[12%] top-[11%] h-2 w-8 rounded-full bg-cream-50/40" />
          <div className="absolute left-[12%] top-[17%] h-1.5 w-14 rounded-full bg-cream-100/25" />
          <div className="absolute inset-x-[12%] bottom-[16%] flex h-[42%] items-end overflow-hidden rounded-[16px] bg-[linear-gradient(160deg,rgba(20,64,49,0.94),rgba(4,18,13,0.78))]">
            <div className="absolute right-[14%] top-[16%] h-[42%] w-[34%] rounded-full bg-[radial-gradient(circle_at_40%_35%,rgba(248,234,220,0.96),rgba(243,210,175,0.6))]" />
            <svg viewBox="0 0 200 80" className="absolute inset-x-0 bottom-0 h-[62%] w-full" preserveAspectRatio="none" aria-hidden="true">
              <path d="M0 48 C 40 24, 70 62, 110 42 S 170 22, 200 44 L 200 80 L 0 80 Z" fill="rgba(4,18,13,0.82)" />
              <path d="M0 60 C 48 40, 80 74, 124 54 S 176 42, 200 56 L 200 80 L 0 80 Z" fill="rgba(3,16,11,0.9)" />
              <path d="M0 57 C 40 47, 78 66, 122 55 S 172 46, 200 53" fill="none" stroke="rgba(165,87,4,0.8)" strokeWidth="1.6" />
            </svg>
          </div>
        </div>
      </div>

      {/* centered invitation */}
      <div className="absolute inset-0 flex items-center justify-center px-8">
        <div
          className={cn(
            "flex max-w-[520px] flex-col items-center text-center transition-all duration-300",
            loading && "scale-[0.985] opacity-45 blur-[1.5px]",
          )}
        >
          <span className="mb-4 inline-flex h-9 w-9 items-center justify-center rounded-full border border-cream-50/20 bg-ink-950/25 text-cream-50/80">
            <Waves size={16} strokeWidth={1.8} />
          </span>
          <h1 className="text-balance text-[clamp(24px,2.7vw,36px)] font-semibold leading-[1.08] tracking-[-0.035em] text-cream-50 text-shadow-soft">
            A quieter way to capture a thought.
          </h1>
          <p className="mt-3 max-w-[400px] text-balance text-[clamp(12px,1.05vw,14px)] leading-relaxed text-cream-100/70">
            {hint ??
              "Bring your screen, camera, and voice together. Keep the recording on this device, with captions ready when you are."}
          </p>
        </div>
      </div>

      {loading && (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-ink-950/35 backdrop-blur-[1px]">
          <LoaderCircle size={26} className="slow-spin text-cream-50/85" />
          <span className="text-[11px] font-semibold uppercase tracking-[0.16em] text-cream-50/75">
            {loadingLabel}
          </span>
        </div>
      )}

      {/* inset frame line */}
      <div className="pointer-events-none absolute inset-0 rounded-[30px] ring-1 ring-inset ring-cream-50/[0.08]" />
    </div>
  );
}

interface RecordingStageArtProps {
  elapsedMs: number;
  summary: string;
  useDemo: boolean;
  error: string | null;
}

/**
 * The stage face while a recording is running. Live preview is intentionally
 * hidden during recording so the machine stays focused on capture, encoding,
 * and audio instead of painting a second video path.
 */
export function RecordingStageArt({ elapsedMs, summary, useDemo, error }: RecordingStageArtProps) {
  return (
    <div className="absolute inset-0 overflow-hidden bg-[linear-gradient(135deg,#03110c_0%,#09251c_46%,#0c2c21_80%,#113a2c_100%)]">
      <div className="pointer-events-none absolute -left-[12%] -top-[28%] h-[74%] w-[54%] rounded-full bg-[radial-gradient(closest-side,rgba(243,210,175,0.16),rgba(243,210,175,0))] blur-2xl" />
      <div className="pointer-events-none absolute -bottom-[34%] -right-[10%] h-[64%] w-[44%] rounded-full bg-[radial-gradient(closest-side,rgba(165,87,4,0.26),rgba(165,87,4,0))] blur-2xl" />

      <div className="absolute inset-0 flex items-center justify-center px-8">
        <div className="flex max-w-[520px] flex-col items-center text-center">
          <div className="mb-5 flex items-center gap-2 rounded-full border border-cream-50/[0.14] bg-ink-950/40 px-4 py-1.5 backdrop-blur-md">
            <span className="rec-dot h-2 w-2 rounded-full bg-coral-400 shadow-[0_0_0_3px_rgba(243,210,175,0.22)]" />
            <span className="text-[10px] font-semibold uppercase tracking-[0.16em] text-cream-50/80">
              Rec
            </span>
            <span className="h-3 w-px bg-white/15" />
            <span className="font-mono text-[13px] font-medium tabular-nums tracking-[-0.02em] text-cream-50">
              {formatElapsed(elapsedMs)}
            </span>
          </div>
          <h1 className="text-balance text-[clamp(24px,2.7vw,36px)] font-semibold leading-[1.08] tracking-[-0.035em] text-cream-50 text-shadow-soft">
            Recording in progress
          </h1>
          <p className="mt-3 max-w-[380px] text-balance text-[clamp(12px,1.05vw,14px)] leading-relaxed text-cream-100/65">
            {summary} is being captured on this device. Stop when you are done and it will save
            to your library.
          </p>
        </div>
      </div>

      <div className="absolute right-4 top-4 flex items-center gap-1.5">
        {useDemo && (
          <span className="flex h-8 items-center gap-1.5 rounded-full border border-white/10 bg-ink-950/50 px-3 text-[10px] font-medium uppercase tracking-[0.12em] text-cream-100/70 backdrop-blur-md">
            Test scene
          </span>
        )}
        {error && (
          <span className="flex h-8 max-w-[260px] items-center gap-2 rounded-full border border-coral-400/25 bg-ink-950/70 px-3 text-[11px] text-cream-100/80 backdrop-blur-md">
            <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-coral-400" />
            <span className="truncate">{error}</span>
          </span>
        )}
      </div>

      <div className="pointer-events-none absolute inset-0 rounded-[30px] ring-1 ring-inset ring-cream-50/[0.08]" />
    </div>
  );
}
