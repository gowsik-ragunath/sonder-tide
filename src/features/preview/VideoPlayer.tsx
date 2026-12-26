import { useEffect, useRef, useState, type CSSProperties } from "react";
import { motion } from "motion/react";
import { LoaderCircle, Play, AlertCircle } from "lucide-react";
import { bridge, isMockUrl } from "@/lib/bridge";
import type { Recording, Transcript } from "@/lib/contracts";
import { clamp, formatClock } from "@/lib/format";
import { MockPoster } from "@/components/MockPoster";

export interface SeekRequest {
  seconds: number;
  nonce: number;
}

interface VideoPlayerProps {
  recording: Recording;
  transcript: Transcript | null;
  captionsOn: boolean;
  seekRequest: SeekRequest | null;
  onTime: (seconds: number) => void;
  onReady?: () => void;
}

/**
 * Custom player over a local Range-enabled MP4. In browser preview mode the
 * same controls drive a simulated timeline over the generated mock poster.
 */
export function VideoPlayer({
  recording,
  transcript,
  captionsOn,
  seekRequest,
  onTime,
  onReady,
}: VideoPlayerProps) {
  const [url, setUrl] = useState<string | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [duration, setDuration] = useState(() => Math.max(0, recording.durationMs / 1000));
  const [currentTime, setCurrentTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [mediaError, setMediaError] = useState<string | null>(null);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const currentRef = useRef(0);
  const lastReportedRef = useRef(0);
  const pendingSeek = useRef<number | null>(null);
  const lastNonce = useRef<number>(-1);
  const onTimeRef = useRef(onTime);
  onTimeRef.current = onTime;
  const onReadyRef = useRef(onReady);
  onReadyRef.current = onReady;
  const readyReported = useRef(false);

  const mock = isMockUrl(url);
  const hasVideo = recording.hasVideo;

  // Resolve the protected local video URL. Card previews use poster.jpg; the
  // player requests the full MP4 only for this route.
  useEffect(() => {
    let cancelled = false;
    readyReported.current = false;
    setUrl(null);
    setLoadFailed(false);
    if (!hasVideo) return;
    bridge
      .getMediaUrl(recording.id, "video.mp4")
      .then((value) => {
        if (!cancelled) setUrl(value);
      })
      .catch(() => {
        if (!cancelled) setLoadFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [recording.id, hasVideo]);

  const reportTime = (seconds: number, force = false) => {
    if (force || Math.abs(seconds - lastReportedRef.current) >= 0.08) {
      lastReportedRef.current = seconds;
      onTimeRef.current(seconds);
    }
  };
  const setTime = (seconds: number, force = false) => {
    currentRef.current = seconds;
    setCurrentTime(seconds);
    reportTime(seconds, force);
  };

  // Simulated playback for the browser mock.
  useEffect(() => {
    if (!mock || !playing) return;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const delta = Math.min(0.1, (now - last) / 1000);
      last = now;
      const next = Math.min(duration, currentRef.current + delta);
      setTime(next, next >= duration);
      if (next >= duration) {
        setPlaying(false);
        return;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mock, playing, duration]);

  // Apply transcript-row seeks. The element may still be loading metadata, so
  // pending seeks are applied from `onLoadedMetadata`.
  useEffect(() => {
    if (!seekRequest || seekRequest.nonce === lastNonce.current) return;
    lastNonce.current = seekRequest.nonce;
    const target = clamp(seekRequest.seconds, 0, Math.max(duration, seekRequest.seconds));
    if (mock) {
      setTime(target, true);
      setPlaying(target < duration);
      return;
    }
    const video = videoRef.current;
    if (video && video.readyState >= 1) {
      video.currentTime = target;
      setTime(target, true);
      void video.play().catch(() => undefined);
    } else {
      pendingSeek.current = target;
      setPlaying(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [seekRequest]);

  const togglePlayback = () => {
    if (!url) return;
    if (mock) {
      if (!playing && currentRef.current >= duration - 0.03) setTime(0);
      setPlaying((value) => !value);
      return;
    }
    const video = videoRef.current;
    if (!video) return;
    if (playing) {
      video.pause();
    } else {
      if (currentRef.current >= duration - 0.05) {
        video.currentTime = 0;
        setTime(0);
      }
      void video.play().catch(() => setMediaError("Playback could not start."));
    }
  };

  const seekTo = (target: number) => {
    const next = clamp(target, 0, duration || target);
    if (mock) {
      setTime(target, true);
      return;
    }
    const video = videoRef.current;
    if (video) {
      if (video.readyState >= 1) video.currentTime = next;
      else pendingSeek.current = next;
    }
    setTime(next, true);
  };

  const onLoadedMetadata = () => {
    const video = videoRef.current;
    if (!video) return;
    if (!readyReported.current) {
      readyReported.current = true;
      onReadyRef.current?.();
    }
    if (Number.isFinite(video.duration) && video.duration > 0) setDuration(video.duration);
    if (pendingSeek.current !== null) {
      const target = clamp(pendingSeek.current, 0, Math.max(video.duration || duration, 0.01));
      pendingSeek.current = null;
      video.currentTime = target;
      setTime(target, true);
      void video.play().catch(() => undefined);
    }
  };

  const currentMs = currentTime * 1000;
  const caption =
    captionsOn && transcript
      ? transcript.segments.find(
          (segment) => currentMs >= segment.startMs && currentMs < segment.endMs,
        )
      : undefined;
  const progress = duration > 0 ? clamp((currentTime / duration) * 100, 0, 100) : 0;

  const showVideoElement = Boolean(url) && !mock;
  const loading = hasVideo && !url && !loadFailed;
  const unavailable = !hasVideo || loadFailed;

  return (
    <div className="group/player relative h-full w-full select-none overflow-hidden bg-ink-950">
      {showVideoElement && (
        <video
          ref={videoRef}
          src={url ?? undefined}
          preload="metadata"
          playsInline
          className="absolute inset-0 h-full w-full bg-ink-950 object-contain"
          onClick={togglePlayback}
          onLoadedMetadata={onLoadedMetadata}
          onDurationChange={onLoadedMetadata}
          onTimeUpdate={(event) => setTime(event.currentTarget.currentTime, true)}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={() => setPlaying(false)}
          onError={() => setMediaError("This video could not be played from the local library.")}
        />
      )}

      {mock && <MockPlaybackSurface seed={recording.id} />}

      {loading && (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-[linear-gradient(150deg,#03110c,#09251c)]">
          <LoaderCircle size={24} className="slow-spin text-cream-100/70" />
          <span className="micro-label text-[9px]">Opening local video</span>
        </div>
      )}

      {unavailable && (
        <div className="absolute inset-0 flex items-center justify-center bg-[linear-gradient(150deg,#03110c,#09251c)] px-8">
          <div className="max-w-[360px] text-center">
            <AlertCircle size={24} className="mx-auto text-amber-300" />
            <h3 className="mt-3 text-[17px] font-semibold tracking-[-0.02em] text-cream-50">
              No playable video yet
            </h3>
            <p className="mt-2 text-[12.5px] leading-relaxed text-cream-100/50">
              {recording.error ??
                "This recording did not finish writing a video. Check the library for details or record a new take."}
            </p>
          </div>
        </div>
      )}

      {mediaError && !unavailable && (
        <div className="absolute inset-0 flex items-center justify-center bg-ink-950/80 px-8 backdrop-blur-sm">
          <div className="max-w-[340px] text-center">
            <AlertCircle size={22} className="mx-auto text-coral-400" />
            <p className="mt-3 text-[13px] leading-relaxed text-cream-100/80">{mediaError}</p>
          </div>
        </div>
      )}

      {/* Top chrome */}
      {mock && (
        <span className="absolute left-4 top-4 z-20 flex h-7 items-center rounded-full border border-white/10 bg-ink-950/55 px-3 text-[10px] font-medium uppercase tracking-[0.12em] text-cream-100/70 backdrop-blur-md">
          Demo playback
        </span>
      )}

      {/* Subtitle overlay */}
      {caption && (
        <motion.div
          key={`${caption.startMs}-${caption.text}`}
          initial={{ opacity: 0, y: 5 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.16 }}
          className="pointer-events-none absolute bottom-[78px] left-1/2 z-20 w-max max-w-[84%] -translate-x-1/2 rounded-2xl border border-white/10 bg-ink-950/72 px-4 py-2 text-center text-[clamp(13px,1.35vw,17px)] font-medium leading-snug text-cream-50 shadow-[0_12px_28px_-14px_rgba(0,0,0,0.8)] backdrop-blur-md"
        >
          {caption.text}
        </motion.div>
      )}

      {/* Center play affordance while paused */}
      {!playing && !loading && !unavailable && !mediaError && (
        <button
          type="button"
          onClick={togglePlayback}
          aria-label="Play recording"
          className="focus-ring absolute left-1/2 top-1/2 z-20 flex h-16 w-16 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-white/25 bg-ink-950/40 text-cream-50 shadow-[0_18px_40px_-16px_rgba(0,0,0,0.8)] backdrop-blur-md transition-all duration-200 hover:scale-105 hover:bg-ink-950/60"
        >
          <Play size={22} fill="currentColor" strokeWidth={0} className="translate-x-[1.5px]" />
        </button>
      )}

      {/* Bottom controls */}
      {!loading && !unavailable && (
        <div
          className="absolute inset-x-0 bottom-0 z-30 bg-gradient-to-t from-ink-950/95 via-ink-950/58 to-transparent px-4 pb-3 pt-14"
          onClick={(event) => event.stopPropagation()}
        >
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={togglePlayback}
              aria-label={playing ? "Pause" : "Play"}
              className="light-orb focus-ring h-9 w-9 shrink-0"
            >
              {playing ? (
                <span className="flex gap-[3px]">
                  <span className="h-3 w-[3px] rounded-full bg-ink-900" />
                  <span className="h-3 w-[3px] rounded-full bg-ink-900" />
                </span>
              ) : (
                <Play size={14} fill="currentColor" strokeWidth={0} className="translate-x-[1px]" />
              )}
            </button>

            <span className="w-[42px] shrink-0 text-right font-mono text-[11px] tabular-nums text-cream-50/85">
              {formatClock(currentTime)}
            </span>

            <input
              type="range"
              aria-label="Seek in recording"
              className="scrubber min-w-0 flex-1"
              min={0}
              max={Math.max(duration, 0.01)}
              step={0.01}
              value={Math.min(currentTime, Math.max(duration, 0.01))}
              onChange={(event) => seekTo(Number(event.target.value))}
              style={{ "--progress": `${progress}%` } as CSSProperties}
            />

            <span className="w-[42px] shrink-0 font-mono text-[11px] tabular-nums text-cream-50/50">
              {formatClock(duration)}
            </span>
          </div>
        </div>
      )}
    </div>
  );
}

function MockPlaybackSurface({ seed }: { seed: string }) {
  return <MockPoster seed={seed} className="h-full w-full" />;
}
