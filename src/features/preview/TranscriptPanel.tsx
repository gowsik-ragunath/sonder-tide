import { useRef, useState } from "react";
import { AlertCircle, FileText, LoaderCircle, MicOff, RotateCw } from "lucide-react";
import type { Recording, Transcript } from "@/lib/contracts";
import { cn, formatClock } from "@/lib/format";

interface TranscriptPanelProps {
  recording: Recording;
  transcript: Transcript | null;
  activeIndex: number;
  onSeek: (ms: number) => void;
  onRetry: () => Promise<void>;
}

export function TranscriptPanel({
  recording,
  transcript,
  activeIndex,
  onSeek,
  onRetry,
}: TranscriptPanelProps) {
  const [retrying, setRetrying] = useState(false);
  const scrollerRef = useRef<HTMLDivElement | null>(null);

  const status = recording.transcriptStatus;
  const hasSegments = Boolean(transcript && transcript.segments.length > 0);
  const showTranscript = hasSegments && status === "ready";
  const showLoading =
    !showTranscript && (status === "pending" || status === "running");
  const showSkipped = !hasSegments && (status === "skipped" || !recording.hasMicrophone);
  const showError = !showTranscript && status === "error";

  const retry = async () => {
    if (retrying) return;
    setRetrying(true);
    try {
      await onRetry();
    } finally {
      setRetrying(false);
    }
  };

  // When a row is clicked, bring it gently into view. Do not follow the
  // playhead automatically, which would fight a reader scrolling the text.
  const handleRowClick = (index: number, startMs: number) => {
    onSeek(startMs);
    const row = scrollerRef.current?.querySelector<HTMLElement>(`[data-cue="${index}"]`);
    row?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  };

  const totalCues = transcript?.segments.length ?? 0;

  return (
    <aside
      aria-label="Transcript"
      className="glass-panel flex h-full min-h-0 flex-col overflow-hidden rounded-[28px]"
    >
      <div className="flex shrink-0 items-start justify-between gap-3 border-b border-white/[0.06] px-5 pb-4 pt-5">
        <div>
          <div className="micro-label text-[9px] text-cream-100/42">Transcript</div>
          <h2 className="mt-1.5 text-[18px] font-semibold leading-none tracking-[-0.025em] text-cream-50">
            Spoken words
          </h2>
          <div className="mt-2 min-h-[15px] text-[10.5px] leading-none text-cream-100/38">
            {showTranscript
              ? `${totalCues} ${totalCues === 1 ? "cue" : "cues"}${
                  transcript?.language ? ` · ${transcript.language.toUpperCase()}` : ""
                }${transcript?.model ? ` · ${transcript.model}` : ""}`
              : showSkipped
                ? "Not available for this take"
                : "Final pass after recording"}
          </div>
        </div>
        <PanelStatusBadge
          label={
            showTranscript
              ? "Ready"
              : showLoading
                ? status === "running"
                  ? "Transcribing"
                  : "Queued"
                : showError
                  ? "Needs a retry"
                  : showSkipped
                    ? "Skipped"
                    : "Unavailable"
          }
          tone={
            showTranscript ? "moss" : showError ? "coral" : showSkipped ? "neutral" : "amber"
          }
          spinning={showLoading || retrying}
        />
      </div>

      {showTranscript && transcript ? (
        <div
          ref={scrollerRef}
          className="custom-scrollbar min-h-0 flex-1 overflow-y-auto px-2.5 py-2.5"
        >
          <div className="flex flex-col gap-0.5">
            {transcript.segments.map((segment, index) => {
              const active = index === activeIndex;
              return (
                <button
                  key={`${segment.startMs}-${index}`}
                  type="button"
                  data-cue={index}
                  aria-current={active ? "true" : undefined}
                  onClick={() => handleRowClick(index, segment.startMs)}
                  className={cn(
                    "focus-ring group flex w-full select-text items-start gap-3 rounded-2xl border px-3 py-2.5 text-left transition-colors duration-150",
                    active
                      ? "border-white/[0.08] bg-cream-50/[0.085]"
                      : "border-transparent hover:bg-white/[0.045]",
                  )}
                >
                  <span
                    className={cn(
                      "mt-[2px] w-9 shrink-0 font-mono text-[9.5px] tabular-nums transition-colors",
                      active
                        ? "text-clay-300"
                        : "text-cream-100/32 group-hover:text-cream-100/50",
                    )}
                  >
                    {formatClock(segment.startMs / 1000)}
                  </span>
                  <span
                    className={cn(
                      "text-[13px] leading-[1.56] tracking-[-0.005em] transition-colors",
                      active ? "text-cream-50" : "text-cream-100/64 group-hover:text-cream-100/85",
                    )}
                  >
                    {segment.text}
                  </span>
                </button>
              );
            })}
          </div>
          <p className="px-3 pb-2 pt-4 text-[10.5px] leading-relaxed text-cream-100/28">
            Click a line to jump to it. Captions are generated once after recording by
            whisper.cpp and stay on this device.
          </p>
        </div>
      ) : showLoading ? (
        <div className="custom-scrollbar min-h-0 flex-1 overflow-y-auto px-5 py-6">
          <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-full border border-amber-300/20 bg-amber-300/[0.08] text-amber-300">
            <LoaderCircle size={18} className="slow-spin" />
          </div>
          <h3 className="mt-4 text-center text-[15px] font-semibold tracking-[-0.015em] text-cream-50">
            {status === "running" ? "Listening through the recording" : "Transcript queued"}
          </h3>
          <p className="mx-auto mt-2 max-w-[230px] text-center text-[12px] leading-relaxed text-cream-100/48">
            whisper.cpp makes one final pass over the whole voice track. Your video is already
            ready to watch; the words will settle in here.
          </p>
          <div className="mt-6 space-y-3" aria-hidden="true">
            {[92, 78, 88, 62, 84, 70].map((width, index) => (
              <div key={index} className="flex items-start gap-3">
                <div className="shimmer mt-1 h-2.5 w-8 shrink-0 rounded-full" />
                <div className="shimmer h-3.5 rounded-full" style={{ width: `${width}%` }} />
              </div>
            ))}
          </div>
          <p className="mt-6 text-center text-[10.5px] text-cream-100/30">
            You can keep using the player and the library while this runs.
          </p>
        </div>
      ) : showError ? (
        <div className="custom-scrollbar min-h-0 flex-1 overflow-y-auto px-5 py-6">
          <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-full border border-coral-400/20 bg-coral-400/[0.08] text-coral-400">
            <AlertCircle size={18} />
          </div>
          <h3 className="mt-4 text-center text-[15px] font-semibold tracking-[-0.015em] text-cream-50">
            The transcript hit a snag
          </h3>
          <p className="mt-2 text-center text-[12px] leading-relaxed text-cream-100/48">
            Your video is safe. Try the final pass again, or install the local transcription tools
            if this is a fresh setup.
          </p>
          <div className="mt-4 rounded-2xl border border-coral-400/15 bg-coral-400/[0.055] px-3.5 py-3 text-[11.5px] leading-relaxed text-cream-100/65">
            {recording.transcriptError ?? "The transcription pass failed unexpectedly."}
          </div>
          <div className="mt-5 flex flex-col items-center gap-3">
            <button
              type="button"
              onClick={() => void retry()}
              disabled={retrying}
              className="primary-pill focus-ring h-10 px-5 text-[12.5px]"
            >
              {retrying ? (
                <LoaderCircle size={14} className="slow-spin" />
              ) : (
                <RotateCw size={13} />
              )}
              {retrying ? "Trying again" : "Retry transcription"}
            </button>
            <p className="text-center text-[10.5px] leading-relaxed text-cream-100/32">
              First time? Run{" "}
              <code className="rounded-md bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10px] text-cream-100/60">
                scripts/setup-whisper.sh
              </code>
            </p>
          </div>
        </div>
      ) : showSkipped ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-6 py-8 text-center">
          <div className="flex h-11 w-11 items-center justify-center rounded-full border border-white/10 bg-white/[0.04] text-cream-100/55">
            <MicOff size={18} />
          </div>
          <h3 className="mt-4 text-[15px] font-semibold tracking-[-0.015em] text-cream-50">
            A quiet take
          </h3>
          <p className="mt-2 max-w-[230px] text-[12px] leading-relaxed text-cream-100/48">
            This recording was made without a microphone, so there are no spoken words to
            transcribe. The video is ready exactly as recorded.
          </p>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-6 py-8 text-center">
          <div className="flex h-11 w-11 items-center justify-center rounded-full border border-white/10 bg-white/[0.04] text-cream-100/55">
            <FileText size={18} />
          </div>
          <h3 className="mt-4 text-[15px] font-semibold tracking-[-0.015em] text-cream-50">
            No transcript yet
          </h3>
          <p className="mt-2 max-w-[230px] text-[12px] leading-relaxed text-cream-100/48">
            Retry the final transcription pass to turn the microphone track into a searchable,
            clickable transcript.
          </p>
          <button
            type="button"
            onClick={() => void retry()}
            disabled={retrying || !recording.hasMicrophone}
            className="ghost-pill mt-4 h-9 px-4 text-[12px] font-medium"
          >
            {retrying ? <LoaderCircle size={13} className="slow-spin" /> : <RotateCw size={13} />}
            Transcribe this take
          </button>
        </div>
      )}
    </aside>
  );
}

function PanelStatusBadge({
  label,
  tone,
  spinning,
}: {
  label: string;
  tone: "moss" | "amber" | "coral" | "neutral";
  spinning?: boolean;
}) {
  const tones: Record<typeof tone, string> = {
    moss: "border-moss-400/25 bg-moss-400/[0.1] text-[#b9d8c8]",
    amber: "border-clay-300/25 bg-clay-300/[0.08] text-clay-300",
    coral: "border-clay-500/50 bg-clay-500/[0.22] text-cream-50",
    neutral: "border-cream-50/10 bg-cream-50/[0.04] text-cream-50/60",
  };
  const dots: Record<typeof tone, string> = {
    moss: "bg-moss-400",
    amber: "bg-clay-300",
    coral: "bg-clay-300",
    neutral: "bg-cream-100/50",
  };
  return (
    <span
      className={cn(
        "inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[10px] font-medium tracking-[0.005em]",
        tones[tone],
      )}
    >
      {spinning ? (
        <LoaderCircle size={10.5} className="slow-spin" />
      ) : (
        <span className={cn("h-1.5 w-1.5 rounded-full", dots[tone])} />
      )}
      {label}
    </span>
  );
}
