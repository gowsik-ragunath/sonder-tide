import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  Captions,
  ChevronLeft,
  FolderOpen,
  LoaderCircle,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import { bridge } from "@/lib/bridge";
import { loadTranscriptionLanguage } from "@/lib/preferences";
import type { Recording } from "@/lib/contracts";
import {
  cn,
  formatDateTime,
  formatDuration,
  formatResolution,
  relativeDay,
} from "@/lib/format";
import { Modal } from "@/components/ui/Modal";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { TranscriptPanel } from "./TranscriptPanel";
import { VideoPlayer, type SeekRequest } from "./VideoPlayer";
import { useRecording } from "./useRecording";

function errorMessage(reason: unknown): string {
  if (reason instanceof Error) return reason.message;
  if (typeof reason === "string") return reason;
  return "Something went wrong. Please try again.";
}

export function PreviewPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const { detail, setDetail, error, loading, refresh } = useRecording(id);

  const [captionsOn, setCaptionsOn] = useState(true);
  const [playheadMs, setPlayheadMs] = useState(0);
  const [seekRequest, setSeekRequest] = useState<SeekRequest | null>(null);
  const [renameOpen, setRenameOpen] = useState(false);
  const [titleDraft, setTitleDraft] = useState("");
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const autoTranscriptionStarted = useRef(false);

  useEffect(() => {
    autoTranscriptionStarted.current = false;
    setCaptionsOn(true);
    setPlayheadMs(0);
    setSeekRequest(null);
    setRenameOpen(false);
    setDeleteOpen(false);
    setActionError(null);
  }, [id]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 4200);
    return () => window.clearTimeout(timer);
  }, [notice]);

  if (loading) {
    return (
      <div className="flex h-full items-center justify-center">
        <div className="flex flex-col items-center gap-3">
          <LoaderCircle size={26} className="slow-spin text-cream-100/65" />
          <span className="micro-label text-[9.5px] text-cream-100/45">Opening recording</span>
        </div>
      </div>
    );
  }

  if (!detail) {
    return (
      <div className="flex h-full items-center justify-center px-6">
        <div className="glass-panel w-full max-w-[440px] rounded-[28px] p-7 text-center">
          <AlertCircle size={24} className="mx-auto text-amber-300" />
          <h1 className="mt-4 text-[21px] font-semibold tracking-[-0.025em] text-cream-50">
            We couldn't open that recording
          </h1>
          <p className="mt-2 text-[13px] leading-relaxed text-cream-100/50">
            {error ?? "It may have been deleted from the library."}
          </p>
          <button
            type="button"
            onClick={() => navigate("/library")}
            className="primary-pill focus-ring mt-6 h-10 px-5 text-[12.5px]"
          >
            Back to library
          </button>
        </div>
      </div>
    );
  }

  const { recording, transcript } = detail;
  const hasTranscript = recording.transcriptStatus === "ready" && Boolean(transcript?.segments.length);
  const captionsAvailable = hasTranscript;
  const showCaptions = captionsOn && captionsAvailable;
  const activeIndex = transcript
    ? transcript.segments.findIndex(
        (segment) => playheadMs >= segment.startMs && playheadMs < segment.endMs,
      )
    : -1;
  const playable = recording.status === "ready" && recording.hasVideo;

  const handleSeekFromTranscript = (ms: number) => {
    setPlayheadMs(ms);
    setSeekRequest({ seconds: ms / 1000 + 0.01, nonce: Date.now() });
  };

  const startPendingTranscription = () => {
    if (!id || autoTranscriptionStarted.current) return;
    const { recording } = detail;
    if (recording.transcriptStatus !== "pending" || !recording.hasMicrophone) return;
    autoTranscriptionStarted.current = true;
    void bridge
      .retryTranscription(id, loadTranscriptionLanguage())
      .then(() => refresh())
      .catch(() => {
        autoTranscriptionStarted.current = false;
      });
  };

  const handleRetry = async () => {
    if (!id) return;
    try {
      await bridge.retryTranscription(id, loadTranscriptionLanguage());
      await refresh();
    } catch (reason) {
      setNotice(errorMessage(reason));
      await refresh();
    }
  };

  const openRename = () => {
    setTitleDraft(recording.title);
    setActionError(null);
    setRenameOpen(true);
  };

  const revealFolder = async () => {
    if (bridge.kind === "mock") {
      setNotice("Open in folder is available in the desktop app.");
      return;
    }
    try {
      await bridge.revealRecording(recording.id);
      setNotice("Opened recording folder.");
    } catch (reason) {
      setNotice(errorMessage(reason));
    }
  };

  const submitRename = async (event: FormEvent) => {
    event.preventDefault();
    if (actionBusy) return;
    const trimmed = titleDraft.trim();
    if (!trimmed) {
      setActionError("Give this recording a name first.");
      return;
    }
    setActionBusy(true);
    setActionError(null);
    try {
      const updated: Recording = await bridge.renameRecording(recording.id, trimmed);
      setDetail((current) => (current ? { ...current, recording: updated } : current));
      setRenameOpen(false);
      setNotice("Recording renamed.");
    } catch (reason) {
      setActionError(errorMessage(reason));
    } finally {
      setActionBusy(false);
    }
  };

  const confirmDelete = async () => {
    if (actionBusy) return;
    setActionBusy(true);
    setActionError(null);
    try {
      await bridge.deleteRecording(recording.id);
      setDeleteOpen(false);
      navigate("/library");
    } catch (reason) {
      setActionError(errorMessage(reason));
      setActionBusy(false);
    }
  };

  return (
    <div className="flex h-full flex-col px-6 pb-3 pt-2 sm:px-8">
      <div className="mx-auto flex h-full w-full max-w-[1280px] min-h-0 flex-col">
        {/* Header */}
        <div className="flex shrink-0 items-center justify-between gap-4">
          <div className="flex min-w-0 items-center gap-3.5">
            <button
              type="button"
              onClick={() => navigate("/library")}
              className="ghost-pill focus-ring h-9 shrink-0 px-3.5 text-[12px] font-medium"
            >
              <ChevronLeft size={15} />
              Library
            </button>
            <div className="min-w-0">
              <div className="flex min-w-0 items-center gap-2.5">
                <h1 className="truncate text-[23px] font-semibold leading-tight tracking-[-0.03em] text-cream-50 sm:text-[26px]">
                  {recording.title}
                </h1>
                <StatusBadge recording={recording} className="hidden shrink-0 sm:inline-flex" />
              </div>
              <div className="mt-1 truncate text-[11px] text-cream-100/42">
                {relativeDay(recording.createdAt)} · {formatDateTime(recording.createdAt)} ·{" "}
                {formatResolution(recording)} · {recording.fps} fps ·{" "}
                {formatDuration(recording.durationMs)}
                {recording.usedDemo ? " · Test scene" : ""}
              </div>
            </div>
          </div>

          <button
            type="button"
            onClick={() => navigate("/")}
            className="ghost-pill focus-ring h-9 shrink-0 px-4 text-[12px] font-medium"
          >
            <Plus size={14} />
            New recording
          </button>
        </div>

        {/* Content */}
        <div className="mt-3 grid min-h-0 flex-1 grid-cols-[minmax(240px,280px)_minmax(0,1fr)] gap-5 xl:grid-cols-[minmax(280px,310px)_minmax(0,1fr)]">
          <div className="min-h-0">
            <TranscriptPanel
              recording={recording}
              transcript={transcript}
              activeIndex={activeIndex}
              onSeek={handleSeekFromTranscript}
              onRetry={handleRetry}
            />
          </div>

          <div className="flex min-h-0 min-w-0 flex-col items-center">
            <div className="flex min-h-0 w-full flex-1 items-center justify-center py-0.5">
              <div className="w-full max-w-[980px]">
                <div className="stage-frame relative aspect-video w-full overflow-hidden rounded-[28px]">
                  {playable ? (
                    <VideoPlayer
                      key={recording.id}
                      recording={recording}
                      transcript={transcript}
                      captionsOn={showCaptions}
                      seekRequest={seekRequest}
                      onTime={(seconds) => setPlayheadMs(seconds * 1000)}
                      onReady={startPendingTranscription}
                    />
                  ) : (
                    <UnavailableStage recording={recording} />
                  )}
                </div>

                <div className="mt-4 flex justify-center">
                  <div className="glass-pill flex items-center gap-1 rounded-full p-1.5">
                    <PreviewAction
                      icon={<Captions size={15} />}
                      label={showCaptions ? "Captions on" : "Captions"}
                      active={showCaptions}
                      disabled={!captionsAvailable}
                      title={
                        captionsAvailable
                          ? showCaptions
                            ? "Hide captions"
                            : "Show captions"
                          : recording.transcriptStatus === "skipped" || !recording.hasMicrophone
                            ? "This recording has no microphone transcript"
                            : "Captions will be available when transcription finishes"
                      }
                      onClick={() => setCaptionsOn((value) => !value)}
                    />
                    <div className="mx-0.5 h-6 w-px bg-white/[0.08]" aria-hidden="true" />
                    <PreviewAction
                      icon={<FolderOpen size={15} />}
                      label="Open folder"
                      onClick={() => void revealFolder()}
                    />
                    <PreviewAction
                      icon={<Pencil size={14} />}
                      label="Rename"
                      onClick={openRename}
                    />
                    <PreviewAction
                      icon={<Trash2 size={14} />}
                      label="Delete"
                      danger
                      onClick={() => {
                        setActionError(null);
                        setDeleteOpen(true);
                      }}
                    />
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>

      <AnimatePresence>
        {notice && (
          <motion.div
            initial={{ opacity: 0, y: -4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0 }}
            className="pointer-events-none fixed left-1/2 top-[58px] z-[70] -translate-x-1/2"
          >
            <div className="glass-pill flex items-center gap-2 rounded-full px-4 py-2 text-[12px] text-cream-100/85">
              <span className="h-1.5 w-1.5 rounded-full bg-coral-400" />
              {notice}
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Rename dialog */}
      <Modal
        open={renameOpen}
        onClose={() => {
          if (!actionBusy) setRenameOpen(false);
        }}
        title="Rename recording"
        description="Give this take a short, recognizable name."
      >
        <form onSubmit={submitRename}>
          <label
            htmlFor="preview-rename-input"
            className="micro-label mb-2 block text-[9.5px] text-cream-100/45"
          >
            Recording title
          </label>
          <input
            id="preview-rename-input"
            autoFocus
            value={titleDraft}
            maxLength={160}
            onChange={(event) => setTitleDraft(event.target.value)}
            className="focus-ring h-12 w-full rounded-2xl border border-white/10 bg-black/25 px-4 text-[14px] font-medium text-cream-50 outline-none placeholder:text-cream-100/30 focus:border-cream-100/30"
            placeholder="Recording title"
          />
          {actionError && (
            <p className="mt-3 flex items-start gap-2 text-[12px] leading-relaxed text-coral-400">
              <AlertCircle size={14} className="mt-0.5 shrink-0" />
              {actionError}
            </p>
          )}
          <div className="mt-6 flex justify-end gap-2.5">
            <button
              type="button"
              disabled={actionBusy}
              onClick={() => setRenameOpen(false)}
              className="ghost-pill h-10 px-4 text-[12.5px] font-medium"
            >
              Cancel
            </button>
            <button type="submit" disabled={actionBusy} className="primary-pill h-10 px-5 text-[12.5px]">
              {actionBusy && <LoaderCircle size={14} className="slow-spin" />}
              Save name
            </button>
          </div>
        </form>
      </Modal>

      {/* Delete dialog */}
      <Modal
        open={deleteOpen}
        onClose={() => {
          if (!actionBusy) setDeleteOpen(false);
        }}
        title="Delete this recording?"
        description={`“${recording.title}”, its video, and its transcript will be removed from this device. This cannot be undone.`}
      >
        {actionError && (
          <p className="mb-3 flex items-start gap-2 text-[12px] leading-relaxed text-coral-400">
            <AlertCircle size={14} className="mt-0.5 shrink-0" />
            {actionError}
          </p>
        )}
        <div className="flex justify-end gap-2.5">
          <button
            type="button"
            disabled={actionBusy}
            onClick={() => setDeleteOpen(false)}
            className="ghost-pill h-10 px-4 text-[12.5px] font-medium"
          >
            Keep recording
          </button>
          <button
            type="button"
            disabled={actionBusy}
            onClick={() => void confirmDelete()}
            className="focus-ring inline-flex h-10 items-center justify-center gap-2 rounded-full bg-coral-500 px-5 text-[12.5px] font-semibold text-cream-50 shadow-[0_10px_26px_-12px_rgba(165,87,4,0.7)] transition-colors hover:bg-clay-600 disabled:opacity-60"
          >
            {actionBusy && <LoaderCircle size={14} className="slow-spin" />}
            Delete forever
          </button>
        </div>
      </Modal>
    </div>
  );
}

function PreviewAction({
  icon,
  label,
  onClick,
  active,
  danger,
  disabled,
  title,
}: {
  icon: ReactNode;
  label: string;
  onClick: () => void;
  active?: boolean;
  danger?: boolean;
  disabled?: boolean;
  title?: string;
}) {
  return (
    <button
      type="button"
      title={title}
      aria-pressed={active}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        "focus-ring inline-flex h-10 items-center gap-1.5 rounded-full px-3.5 text-[12px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-35",
        active
          ? "bg-cream-50/[0.1] text-cream-50"
          : danger
            ? "text-cream-100/62 hover:bg-coral-500/15 hover:text-coral-400"
            : "text-cream-100/62 hover:bg-white/[0.06] hover:text-cream-50",
      )}
    >
      {icon}
      {label}
      {active && <span className="ml-0.5 h-1.5 w-1.5 rounded-full bg-cream-100" />}
    </button>
  );
}

function UnavailableStage({ recording }: { recording: Recording }) {
  const isError = recording.status === "error";
  const isBusy = recording.status === "recording" || recording.status === "finalizing";
  return (
    <div className="absolute inset-0 flex items-center justify-center bg-[linear-gradient(150deg,#03110c,#09251c)] px-8">
      <div className="max-w-[380px] text-center">
        {isBusy ? (
          <LoaderCircle size={24} className="slow-spin mx-auto text-cream-100/70" />
        ) : (
          <AlertCircle size={24} className={cn("mx-auto", isError ? "text-coral-400" : "text-amber-300")} />
        )}
        <h2 className="mt-3 text-[19px] font-semibold tracking-[-0.025em] text-cream-50">
          {isBusy ? "The video is still being prepared" : isError ? "This take needs another look" : "No playable video yet"}
        </h2>
        <p className="mt-2 text-[12.5px] leading-relaxed text-cream-100/50">
          {recording.error ??
            (isBusy
              ? "Finalizing happens automatically when a recording stops. This page will update as soon as the video is ready."
              : "This recording did not finish writing a video. You can delete it and try a new take.")}
        </p>
      </div>
    </div>
  );
}
