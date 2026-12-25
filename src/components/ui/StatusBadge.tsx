import { LoaderCircle } from "lucide-react";
import type { Recording } from "@/lib/contracts";
import { cn } from "@/lib/format";

type Tone = "moss" | "amber" | "coral" | "neutral";

const toneClasses: Record<Tone, string> = {
  moss: "border-moss-400/25 bg-moss-400/[0.12] text-[#b9d8c8]",
  amber: "border-clay-300/25 bg-clay-300/[0.1] text-clay-300",
  coral: "border-clay-500/50 bg-clay-500/[0.26] text-cream-50",
  neutral: "border-white/10 bg-white/[0.06] text-cream-100/70",
};

const dotClasses: Record<Tone, string> = {
  moss: "bg-moss-400",
  amber: "bg-clay-300",
  coral: "bg-clay-300",
  neutral: "bg-cream-100/50",
};

export function recordingBadge(recording: Recording): {
  label: string;
  tone: Tone;
  spinning?: boolean;
  pulsing?: boolean;
} {
  if (recording.status === "error") {
    return { label: "Needs attention", tone: "coral" };
  }
  if (recording.status === "recording") {
    return { label: "Recording", tone: "coral", pulsing: true };
  }
  if (recording.status === "finalizing") {
    return { label: "Finalizing", tone: "amber", spinning: true };
  }
  if (recording.transcriptStatus === "running") {
    return { label: "Transcribing", tone: "amber", spinning: true };
  }
  if (recording.transcriptStatus === "pending" && recording.hasMicrophone && recording.hasVideo) {
    return { label: "Finishing captions", tone: "amber", spinning: true };
  }
  if (recording.transcriptStatus === "error") {
    return { label: "Captions need attention", tone: "coral" };
  }
  return { label: "Ready", tone: "moss" };
}

export function StatusBadge({
  recording,
  className,
}: {
  recording: Recording;
  className?: string;
}) {
  const badge = recordingBadge(recording);
  return (
    <span
      className={cn(
        "inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-[10.5px] font-medium tracking-[0.01em] backdrop-blur-md",
        toneClasses[badge.tone],
        className,
      )}
    >
      {badge.spinning ? (
        <LoaderCircle size={11} className="slow-spin" />
      ) : (
        <span
          className={cn(
            "h-1.5 w-1.5 rounded-full",
            dotClasses[badge.tone],
            badge.pulsing && "rec-dot",
          )}
        />
      )}
      {badge.label}
    </span>
  );
}
