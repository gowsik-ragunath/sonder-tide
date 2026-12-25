import { useEffect } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Eye, EyeOff, LoaderCircle, LockKeyhole } from "lucide-react";
import { cn, formatElapsed } from "@/lib/format";
import { IdleStageArt, RecordingStageArt } from "./IdleStageArt";
import { PreviewCanvas } from "./PreviewCanvas";
import { RecorderToolbar } from "./RecorderToolbar";
import { useRecorderController, type RecorderPhase } from "./useRecorderController";

const STAGE_WIDTH = "min(900px, 76vw, calc((100vh - 286px) * 16 / 9))";

export function RecorderPage() {
  const controller = useRecorderController();
  const {
    devices,
    devicesError,
    config,
    phase,
    previewUrl,
    status,
    error,
    hasPreviewFrame,
    hasVideo,
    startPreview,
    stopPreview,
    record,
  } = controller;

  // Escape stops a preview, but never interrupts an active recording.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && phase === "preview") {
        void stopPreview();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [phase, stopPreview]);

  const recording = phase === "recording" || phase === "stopping";
  // The live preview socket is closed while recording: the stage only shows
  // a calm "Recording in progress" face, which keeps preview work off the
  // capture path.
  const showPreviewCanvas = Boolean(previewUrl) && !recording;
  const hasFeed = showPreviewCanvas && hasPreviewFrame;
  const showArt = !recording && (!previewUrl || !hasPreviewFrame || phase === "error");
  // When a preview URL exists but frames have not arrived yet, keep the canvas
  // mounted (so the socket connects) and cover it with the art/loading layer.
  const coverWithArt = showArt;
  const artLoading =
    phase === "preparing" ||
    phase === "arming" ||
    (Boolean(previewUrl) && !hasPreviewFrame && phase === "preview");

  const loadingLabel =
    phase === "preparing"
      ? "Opening capture"
      : phase === "arming" || phase === "recording"
        ? "Waiting for sources"
        : "Connecting preview";

  const artHint =
    phase === "error"
      ? "Nothing is lost. Check the note above, adjust a source, or try again."
      : devicesError
        ? `We could not list every device (${devicesError}). You can still choose a source that is available.`
        : devices === null
          ? "Looking for screens, cameras, and microphones..."
          : undefined;

  const elapsedMs = status?.elapsedMs ?? 0;
  const summary = sourceSummary(config);
  const previewButtonDisabled =
    !hasVideo ||
    phase === "preparing" ||
    phase === "arming" ||
    phase === "recording" ||
    phase === "stopping";
  const orbDisabled =
    phase === "preparing" ||
    phase === "arming" ||
    phase === "stopping" ||
    (!hasVideo && phase !== "recording");
  const orbLabel = orbStatus(phase, hasVideo, Boolean(error));

  return (
    <div
      className={cn(
        "flex h-full flex-col items-center overflow-hidden px-5 pb-2 pt-2",
        recording && "recording-mode",
      )}
    >
      <div className="flex min-h-0 flex-col" style={{ width: STAGE_WIDTH }}>
        {/* Meta row above the stage */}
        <div className="mb-2 flex h-[18px] shrink-0 items-center justify-between gap-4">
          <div className="flex items-center gap-2.5">
            <span className="micro-label text-[9.5px] text-cream-100/55">New recording</span>
            <span className="h-px w-7 bg-cream-100/20" />
            <span className="text-[10px] font-medium tracking-[0.01em] text-cream-100/34">
              {config.useDemo ? "Local test scene" : "Stays on this device"}
            </span>
          </div>
          <div className="flex items-center gap-2.5 text-[10px] font-medium tracking-[0.02em] text-cream-100/45">
            <span>{summary}</span>
            <span className="h-1 w-1 rounded-full bg-cream-100/25" />
            <span className="font-mono text-[9.5px] uppercase tracking-[0.04em] text-cream-100/38">
              {config.resolution} · 24 fps
            </span>
          </div>
        </div>

        {/* Stage with ghost cards behind */}
        <div className="relative shrink-0">
          {!recording && (
            <>
              <div
                aria-hidden="true"
                className="ghost-card-back absolute inset-0 translate-y-[11px] rotate-[-1.5deg] scale-[0.968] rounded-[30px]"
              />
              <div
                aria-hidden="true"
                className="ghost-card-back absolute inset-0 translate-y-[7px] rotate-[1.05deg] scale-[0.985] rounded-[30px] opacity-80"
              />
            </>
          )}

          <div className="stage-frame relative aspect-video w-full overflow-hidden rounded-[30px]">
            {showPreviewCanvas && (
              <div className={cn("absolute inset-0 transition-opacity duration-300", hasPreviewFrame ? "opacity-100" : "opacity-0")}>
                <PreviewCanvas
                  previewUrl={previewUrl}
                  mockConfig={config}
                  onFrame={controller.onPreviewFrame}
                />
              </div>
            )}

            {recording && (
              <RecordingStageArt elapsedMs={elapsedMs} summary={summary} error={error} />
            )}

            {coverWithArt && (
              <IdleStageArt loading={artLoading} loadingLabel={loadingLabel} hint={artHint} />
            )}

            {/* Live feed chrome */}
            {hasFeed && (
              <>
                <div className="pointer-events-none absolute inset-x-0 top-0 h-24 bg-gradient-to-b from-ink-950/45 to-transparent" />
                <div className="pointer-events-none absolute inset-0 rounded-[30px] ring-1 ring-inset ring-white/[0.08]" />
                <div className="absolute left-4 top-4 flex items-center gap-2">
                  <AnimatePresence mode="popLayout" initial={false}>
                    {recording ? (
                      <motion.div
                        key="rec"
                        initial={{ opacity: 0, y: -4, scale: 0.96 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, scale: 0.96 }}
                        className="flex h-8 items-center gap-2 rounded-full border border-white/10 bg-ink-950/60 px-3 text-cream-50 shadow-[0_8px_22px_-12px_rgba(0,0,0,0.7)] backdrop-blur-md"
                      >
                        <span className="rec-dot h-2 w-2 rounded-full bg-coral-400 shadow-[0_0_0_3px_rgba(243,210,175,0.22)]" />
                        <span className="text-[10px] font-semibold uppercase tracking-[0.16em]">Rec</span>
                        <span className="h-3 w-px bg-white/15" />
                        <span className="font-mono text-[12px] font-medium tabular-nums tracking-[-0.02em]">
                          {formatElapsed(elapsedMs)}
                        </span>
                      </motion.div>
                    ) : (
                      <motion.div
                        key="preview"
                        initial={{ opacity: 0, y: -4, scale: 0.96 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, scale: 0.96 }}
                        className="flex h-8 items-center gap-2 rounded-full border border-white/10 bg-ink-950/50 px-3 text-cream-50/85 backdrop-blur-md"
                      >
                        <span className="h-1.5 w-1.5 rounded-full bg-cream-100" />
                        <span className="text-[10px] font-semibold uppercase tracking-[0.16em]">Preview</span>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>

                <div className="absolute right-4 top-4 flex items-center gap-1.5">
                  {config.useDemo && (
                    <span className="flex h-8 items-center gap-1.5 rounded-full border border-white/10 bg-ink-950/50 px-3 text-[10px] font-medium uppercase tracking-[0.12em] text-cream-100/70 backdrop-blur-md">
                      Test scene
                    </span>
                  )}
                  {recording && error && (
                    <span className="flex h-8 max-w-[260px] items-center gap-2 rounded-full border border-coral-400/25 bg-ink-950/70 px-3 text-[11px] text-cream-100/80 backdrop-blur-md">
                      <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-coral-400" />
                      <span className="truncate">{error}</span>
                    </span>
                  )}
                </div>
              </>
            )}
          </div>
        </div>

        {/* Toolbar */}
        {!recording && (
          <div className="mt-[18px] flex shrink-0 justify-center">
            <RecorderToolbar controller={controller} devices={devices} />
          </div>
        )}

        {/* Action row */}
        <div className="mt-2.5 grid shrink-0 grid-cols-[1fr_auto_1fr] items-center">
          <div className="flex justify-end pr-4">
            {!recording && (
            <button
              type="button"
              disabled={previewButtonDisabled}
              onClick={() => void (phase === "preview" ? stopPreview() : startPreview())}
              className="ghost-pill focus-ring h-9 px-4 text-[12px] font-medium tracking-[-0.005em] disabled:cursor-not-allowed"
            >
              {phase === "preview" ? (
                <>
                  <EyeOff size={14} />
                  Stop preview
                </>
              ) : phase === "preparing" || phase === "arming" ? (
                <>
                  <LoaderCircle size={14} className="slow-spin" />
                  {phase === "preparing" ? "Opening..." : "Waiting..."}
                </>
              ) : (
                <>
                  <Eye size={14} />
                  Preview sources
                </>
              )}
            </button>
            )}
          </div>

          <div className="flex flex-col items-center">
            <button
              type="button"
              aria-label={orbLabel.aria}
              title={orbLabel.aria}
              disabled={orbDisabled}
              data-mode={phase === "recording" ? "recording" : "idle"}
              onClick={() => void record()}
              className={cn(
                "record-orb focus-ring",
                (phase === "preparing" || phase === "arming" || phase === "stopping") && "orb-wait-ring",
              )}
            >
              {phase === "preparing" || phase === "arming" || phase === "stopping" ? (
                <LoaderCircle size={24} strokeWidth={2} className="slow-spin" />
              ) : phase === "recording" ? (
                <span className="h-[21px] w-[21px] rounded-[6px] bg-ink-900" />
              ) : (
                <span className="h-[25px] w-[25px] rounded-full bg-ink-900 shadow-[0_0_0_4px_rgba(9,37,28,0.12)]" />
              )}
            </button>
            <span
              className={cn(
                "mt-2 text-[11px] font-medium tracking-[0.005em] transition-colors",
                phase === "recording" ? "text-cream-50/90" : "text-cream-100/50",
              )}
            >
              {orbLabel.text}
            </span>
          </div>

          {!recording && (
          <div className="hidden min-w-0 justify-start pl-4 lg:flex">
            <div className="flex max-w-[185px] flex-col gap-1.5">
              <span className="micro-label flex items-center gap-1.5 text-[9px] text-cream-100/45">
                <LockKeyhole size={11} strokeWidth={2} />
                On this device
              </span>
              <span className="text-[11.5px] leading-snug text-cream-100/38">
                {config.microphoneSource
                  ? "Final captions are written after you stop."
                  : "Add a microphone for a final transcript."}
              </span>
            </div>
          </div>
          )}
        </div>
      </div>

      {/* Screen-reader status, also useful for automation */}
      <span className="sr-only" role="status" aria-live="polite">
        {status ? `${status.phase}${status.message ? `: ${status.message}` : ""}` : phase}
      </span>
    </div>
  );
}

function sourceSummary(config: {
  screenSource: string | null;
  cameraSource: string | null;
  microphoneSource: string | null;
}): string {
  const parts: string[] = [];
  if (config.screenSource) parts.push("Screen");
  if (config.cameraSource) parts.push("Camera");
  if (config.microphoneSource) parts.push("Mic");
  return parts.length > 0 ? parts.join(" + ") : "No sources selected";
}

function orbStatus(
  phase: RecorderPhase,
  hasVideo: boolean,
  hasError: boolean,
): { text: string; aria: string } {
  switch (phase) {
    case "preparing":
      return { text: "Getting things ready", aria: "Opening capture" };
    case "preview":
      return { text: "Ready when you are", aria: "Start recording" };
    case "arming":
      return { text: "Waiting for sources", aria: "Waiting for sources before recording" };
    case "recording":
      return { text: "Click to stop & save", aria: "Stop recording and save" };
    case "stopping":
      return { text: "Finishing recording", aria: "Finishing recording" };
    case "error":
      return hasVideo
        ? { text: "Try again", aria: "Try recording again" }
        : { text: "Add a source to begin", aria: "No sources selected" };
    default:
      return hasVideo
        ? { text: "Click to record", aria: "Start recording" }
        : {
            text: "Add a source to begin",
            aria: hasError ? "No sources selected" : "Choose a screen or camera",
          };
  }
}
