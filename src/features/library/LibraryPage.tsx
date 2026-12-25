import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  ArrowUpDown,
  ArrowUpRight,
  Check,
  ChevronLeft,
  ChevronRight,
  FolderOpen,
  Layers,
  LayoutGrid,
  LoaderCircle,
  Pencil,
  Play,
  Plus,
  Trash2,
} from "lucide-react";
import { bridge, isMockUrl } from "@/lib/bridge";
import type { Recording } from "@/lib/contracts";
import {
  cn,
  formatDateTime,
  formatDuration,
  formatResolution,
  relativeDay,
} from "@/lib/format";
import { useMediaUrl } from "@/lib/useMediaUrl";
import { Modal } from "@/components/ui/Modal";
import { MockPoster } from "@/components/MockPoster";
import { Logo } from "@/components/ui/Logo";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { useLibrary } from "./useLibrary";

type SortKey = "newest" | "oldest" | "longest" | "shortest";
type ViewMode = "deck" | "grid";

const SORT_LABELS: Record<SortKey, string> = {
  newest: "Newest first",
  oldest: "Oldest first",
  longest: "Longest first",
  shortest: "Shortest first",
};

const DECK_WIDTH = "min(860px, 70vw, calc((100vh - 330px) * 16 / 9))";

export function LibraryPage() {
  const navigate = useNavigate();
  const { recordings, setRecordings, error, refresh, loading } = useLibrary();

  const [sort, setSort] = useState<SortKey>("newest");
  const [view, setView] = useState<ViewMode>("deck");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [sortOpen, setSortOpen] = useState(false);
  const [renameTarget, setRenameTarget] = useState<Recording | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Recording | null>(null);
  const [titleDraft, setTitleDraft] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const sorted = useMemo(() => {
    const list = [...(recordings ?? [])];
    list.sort((a, b) => {
      switch (sort) {
        case "oldest":
          return Date.parse(a.createdAt) - Date.parse(b.createdAt);
        case "longest":
          return b.durationMs - a.durationMs;
        case "shortest":
          return a.durationMs - b.durationMs;
        default:
          return Date.parse(b.createdAt) - Date.parse(a.createdAt);
      }
    });
    return list;
  }, [recordings, sort]);

  useEffect(() => {
    if (sorted.length === 0) {
      if (selectedId !== null) setSelectedId(null);
      return;
    }
    if (!selectedId || !sorted.some((item) => item.id === selectedId)) {
      setSelectedId(sorted[0].id);
    }
  }, [sorted, selectedId]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 4200);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const selectedIndex = Math.max(
    0,
    sorted.findIndex((item) => item.id === selectedId),
  );
  const selected = sorted[selectedIndex] ?? null;
  const count = sorted.length;
  const prev = count > 1 ? sorted[(selectedIndex - 1 + count) % count] : null;
  const next = count > 1 ? sorted[(selectedIndex + 1) % count] : null;

  const open = (id: string) => navigate(`/recordings/${id}`);

  const selectBy = (delta: number) => {
    if (count === 0) return;
    const nextIndex = (selectedIndex + delta + count) % count;
    setSelectedId(sorted[nextIndex].id);
  };

  useEffect(() => {
    if (view !== "deck" || renameTarget || deleteTarget || sortOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        selectBy(-1);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        selectBy(1);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view, renameTarget, deleteTarget, sortOpen, selectedIndex, count, sorted]);

  const beginRename = (recording: Recording) => {
    setRenameTarget(recording);
    setTitleDraft(recording.title);
    setActionError(null);
    setActionBusy(false);
  };

  const submitRename = async (event: FormEvent) => {
    event.preventDefault();
    if (!renameTarget || actionBusy) return;
    const trimmed = titleDraft.trim();
    if (!trimmed) {
      setActionError("Give this recording a name first.");
      return;
    }
    setActionBusy(true);
    setActionError(null);
    try {
      const updated = await bridge.renameRecording(renameTarget.id, trimmed);
      setRecordings((list) =>
        list ? list.map((item) => (item.id === updated.id ? updated : item)) : list,
      );
      setRenameTarget(null);
      setNotice("Recording renamed.");
    } catch (reason) {
      setActionError(reason instanceof Error ? reason.message : "Could not rename the recording.");
    } finally {
      setActionBusy(false);
    }
  };

  const confirmDelete = async () => {
    if (!deleteTarget || actionBusy) return;
    const target = deleteTarget;
    setActionBusy(true);
    setActionError(null);
    try {
      await bridge.deleteRecording(target.id);
      setRecordings((list) => list?.filter((item) => item.id !== target.id) ?? list);
      if (selectedId === target.id) setSelectedId(null);
      setDeleteTarget(null);
      setNotice(`Deleted “${target.title}”.`);
      void refresh();
    } catch (reason) {
      setActionError(reason instanceof Error ? reason.message : "Could not delete the recording.");
    } finally {
      setActionBusy(false);
    }
  };

  const openDelete = (recording: Recording) => {
    setDeleteTarget(recording);
    setActionError(null);
    setActionBusy(false);
  };

  const revealFolder = async (recording: Recording) => {
    if (bridge.kind === "mock") {
      setNotice("Open in folder is available in the desktop app.");
      return;
    }
    try {
      await bridge.revealRecording(recording.id);
      setNotice("Opened recording folder.");
    } catch (reason) {
      setNotice(reason instanceof Error ? reason.message : "Could not open the recording folder.");
    }
  };

  return (
    <div className="flex h-full flex-col px-6 pb-3 pt-2 sm:px-8">
      <div className="mx-auto flex h-full w-full max-w-[1240px] min-h-0 flex-col">
        {/* Header */}
        <div className="flex shrink-0 flex-wrap items-end justify-between gap-4">
          <div>
            <div className="micro-label mb-1.5 text-[9.5px] text-cream-100/45">
              Your recordings
            </div>
            <h1 className="text-[32px] font-semibold leading-none tracking-[-0.035em] text-cream-50">
              Library
            </h1>
          </div>

          <div className="flex items-center gap-3">
            <span className="hidden text-[12px] text-cream-100/40 md:inline">
              {loading
                ? "Opening your shelf..."
                : `${count} ${count === 1 ? "recording" : "recordings"} · kept on this device`}
            </span>
            <div
              className="glass-pill flex items-center gap-0.5 rounded-full p-1"
              role="group"
              aria-label="Library view"
            >
              <ViewToggle
                active={view === "deck"}
                icon={<Layers size={14} />}
                label="Deck"
                onClick={() => setView("deck")}
              />
              <ViewToggle
                active={view === "grid"}
                icon={<LayoutGrid size={14} />}
                label="Grid"
                onClick={() => setView("grid")}
              />
            </div>
          </div>
        </div>

        {error && (
          <div className="mt-3 flex shrink-0 items-center justify-between gap-3 rounded-2xl border border-coral-400/20 bg-coral-400/[0.08] px-4 py-2 text-[12px] text-cream-100/80">
            <span className="flex items-center gap-2">
              <AlertCircle size={14} className="text-coral-400" />
              {error}
            </span>
            <button
              type="button"
              onClick={() => void refresh()}
              className="rounded-full border border-white/10 px-3 py-1 text-[11px] font-medium text-cream-50 hover:bg-white/5"
            >
              Try again
            </button>
          </div>
        )}

        <AnimatePresence>
          {notice && (
            <motion.div
              initial={{ opacity: 0, y: -4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0 }}
              className="pointer-events-none fixed left-1/2 top-[58px] z-[70] -translate-x-1/2"
            >
              <div className="glass-pill flex items-center gap-2 rounded-full px-4 py-2 text-[12px] text-cream-100/85">
                <span className="h-1.5 w-1.5 rounded-full bg-moss-400" />
                {notice}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Body */}
        {loading ? (
          <LibrarySkeleton />
        ) : sorted.length === 0 ? (
          <EmptyLibrary onCreate={() => navigate("/")} />
        ) : view === "deck" && selected ? (
          <div className="flex min-h-0 flex-1 flex-col items-center justify-center pt-1">
            <div className="relative" style={{ width: DECK_WIDTH }}>
              <div className="relative aspect-video w-full [perspective:1400px]">
                {/* Neighbor cards peeking behind the focused card */}
                {prev ? (
                  <NeighborCard
                    recording={prev}
                    side="left"
                    onClick={() => setSelectedId(prev.id)}
                  />
                ) : (
                  <div
                    aria-hidden="true"
                    className="ghost-card-back absolute left-[-6.5%] top-1/2 z-0 h-[84%] w-[86%] -translate-y-1/2 -rotate-[3deg] rounded-[26px] opacity-70"
                  />
                )}
                {next ? (
                  <NeighborCard
                    recording={next}
                    side="right"
                    onClick={() => setSelectedId(next.id)}
                  />
                ) : (
                  <div
                    aria-hidden="true"
                    className="ghost-card-back absolute right-[-6.5%] top-1/2 z-0 h-[84%] w-[86%] -translate-y-1/2 rotate-[3deg] rounded-[26px] opacity-70"
                  />
                )}

                <AnimatePresence initial={false}>
                  <motion.div
                    key={selected.id}
                    className="absolute inset-0 z-10"
                    initial={{ opacity: 0, y: 12, scale: 0.965 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.975 }}
                    transition={{ type: "spring", stiffness: 320, damping: 32 }}
                  >
                    <FocusedCard
                      recording={selected}
                      index={selectedIndex}
                      total={count}
                      onOpen={() => open(selected.id)}
                    />
                  </motion.div>
                </AnimatePresence>

                {count > 1 && (
                  <>
                    <button
                      type="button"
                      aria-label="Previous recording"
                      onClick={() => selectBy(-1)}
                      className="glass-pill focus-ring absolute left-3 top-1/2 z-20 flex h-10 w-10 -translate-y-1/2 items-center justify-center rounded-full text-cream-50/80 transition-transform hover:scale-105 hover:text-cream-50"
                    >
                      <ChevronLeft size={18} />
                    </button>
                    <button
                      type="button"
                      aria-label="Next recording"
                      onClick={() => selectBy(1)}
                      className="glass-pill focus-ring absolute right-3 top-1/2 z-20 flex h-10 w-10 -translate-y-1/2 items-center justify-center rounded-full text-cream-50/80 transition-transform hover:scale-105 hover:text-cream-50"
                    >
                      <ChevronRight size={18} />
                    </button>
                  </>
                )}
              </div>
            </div>

            {/* Floating action pill */}
            <div className="relative z-40 mt-5">
              <div className="glass-pill flex items-center gap-1 rounded-full p-1.5">
                <button
                  type="button"
                  onClick={() => open(selected.id)}
                  className="primary-pill focus-ring h-10 px-4 text-[12.5px]"
                >
                  <Play size={13} fill="currentColor" strokeWidth={0} />
                  Open
                </button>
                <PillAction
                  icon={<Pencil size={14} />}
                  label="Rename"
                  onClick={() => beginRename(selected)}
                />
                <PillAction
                  icon={<FolderOpen size={14} />}
                  label="Open folder"
                  onClick={() => void revealFolder(selected)}
                />
                <div className="relative">
                  <PillAction
                    icon={<ArrowUpDown size={14} />}
                    label={SORT_LABELS[sort]}
                    onClick={() => setSortOpen((value) => !value)}
                    ariaExpanded={sortOpen}
                  />
                  <AnimatePresence>
                    {sortOpen && (
                      <>
                        <button
                          type="button"
                          tabIndex={-1}
                          aria-label="Close sorting menu"
                          className="fixed inset-0 z-30 cursor-default"
                          onClick={() => setSortOpen(false)}
                        />
                        <motion.div
                          initial={{ opacity: 0, y: 8, scale: 0.97 }}
                          animate={{ opacity: 1, y: 0, scale: 1 }}
                          exit={{ opacity: 0, y: 6, scale: 0.98 }}
                          transition={{ type: "spring", stiffness: 420, damping: 32 }}
                          role="menu"
                          aria-label="Sort recordings"
                          className="popover-panel absolute bottom-[calc(100%+12px)] right-0 z-40 w-[190px] origin-bottom-right rounded-[20px] p-1.5"
                        >
                          {(Object.keys(SORT_LABELS) as SortKey[]).map((key) => (
                            <button
                              key={key}
                              type="button"
                              role="menuitemradio"
                              aria-checked={sort === key}
                              onClick={() => {
                                setSort(key);
                                setSortOpen(false);
                              }}
                              className={cn(
                                "focus-ring flex h-9 w-full items-center justify-between rounded-xl px-3 text-left text-[12px] font-medium transition-colors",
                                sort === key
                                  ? "bg-cream-50/[0.09] text-cream-50"
                                  : "text-cream-100/60 hover:bg-white/[0.05] hover:text-cream-50",
                              )}
                            >
                              {SORT_LABELS[key]}
                              {sort === key && <Check size={13} />}
                            </button>
                          ))}
                        </motion.div>
                      </>
                    )}
                  </AnimatePresence>
                </div>
                <span className="mx-0.5 h-6 w-px bg-white/[0.08]" aria-hidden="true" />
                <PillAction
                  icon={<Trash2 size={14} />}
                  label="Delete"
                  danger
                  onClick={() => openDelete(selected)}
                />
              </div>
            </div>

            {/* Filmstrip */}
            {count > 1 && (
              <div className="no-scrollbar mt-4 flex max-w-[min(92vw,880px)] items-center gap-1.5 overflow-x-auto px-2 py-0.5">
                {sorted.map((item, index) => {
                  const isSelected = item.id === selected.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setSelectedId(item.id)}
                      aria-current={isSelected}
                      className={cn(
                        "focus-ring flex h-8 max-w-[210px] shrink-0 items-center gap-2 rounded-full px-3 text-[11.5px] font-medium transition-colors",
                        isSelected
                          ? "bg-cream-50 text-ink-900 shadow-[0_6px_18px_-8px_rgba(0,0,0,0.6)]"
                          : "text-cream-100/48 hover:bg-white/[0.05] hover:text-cream-50",
                      )}
                    >
                      <span
                        className={cn(
                          "font-mono text-[9.5px] tabular-nums",
                          isSelected ? "text-ink-900/50" : "text-cream-100/30",
                        )}
                      >
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <span className="truncate">{item.title}</span>
                      <span
                        className={cn(
                          "font-mono text-[9.5px] tabular-nums",
                          isSelected ? "text-ink-900/55" : "text-cream-100/30",
                        )}
                      >
                        {formatDuration(item.durationMs)}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        ) : (
          <GridView
            recordings={sorted}
            onOpen={open}
            onCreate={() => navigate("/")}
            onRename={beginRename}
            onDelete={openDelete}
            onReveal={(recording) => void revealFolder(recording)}
          />
        )}
      </div>

      {/* Rename dialog */}
      <Modal
        open={Boolean(renameTarget)}
        onClose={() => {
          if (!actionBusy) setRenameTarget(null);
        }}
        title="Rename recording"
        description="Give this take a short, recognizable name."
      >
        <form onSubmit={submitRename}>
          <label htmlFor="rename-input" className="micro-label mb-2 block text-[9.5px] text-cream-100/45">
            Recording title
          </label>
          <input
            id="rename-input"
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
              onClick={() => setRenameTarget(null)}
              className="ghost-pill h-10 px-4 text-[12.5px] font-medium"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={actionBusy}
              className="primary-pill h-10 px-5 text-[12.5px]"
            >
              {actionBusy && <LoaderCircle size={14} className="slow-spin" />}
              Save name
            </button>
          </div>
        </form>
      </Modal>

      {/* Delete dialog */}
      <Modal
        open={Boolean(deleteTarget)}
        onClose={() => {
          if (!actionBusy) setDeleteTarget(null);
        }}
        title="Delete this recording?"
        description={
          deleteTarget
            ? `“${deleteTarget.title}” and its transcript will be removed from this device. This cannot be undone.`
            : undefined
        }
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
            onClick={() => setDeleteTarget(null)}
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

function ViewToggle({
  active,
  icon,
  label,
  onClick,
}: {
  active: boolean;
  icon: ReactNode;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={cn(
        "focus-ring inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-[11.5px] font-medium transition-colors",
        active
          ? "bg-cream-50 text-ink-900 shadow-[0_4px_12px_rgba(0,0,0,0.25)]"
          : "text-cream-100/60 hover:bg-white/[0.06] hover:text-cream-50",
      )}
    >
      {icon}
      {label}
    </button>
  );
}

function PillAction({
  icon,
  label,
  onClick,
  danger,
  ariaExpanded,
}: {
  icon: ReactNode;
  label: string;
  onClick: () => void;
  danger?: boolean;
  ariaExpanded?: boolean;
}) {
  return (
    <button
      type="button"
      aria-expanded={ariaExpanded}
      aria-haspopup={ariaExpanded === undefined ? undefined : "menu"}
      onClick={onClick}
      className={cn(
        "focus-ring inline-flex h-10 items-center gap-1.5 rounded-full px-3.5 text-[12px] font-medium transition-colors",
        danger
          ? "text-cream-100/62 hover:bg-coral-500/15 hover:text-coral-400"
          : "text-cream-100/62 hover:bg-white/[0.06] hover:text-cream-50",
      )}
    >
      {icon}
      <span className="max-w-[120px] truncate">{label}</span>
    </button>
  );
}

function RecordingPoster({
  recording,
  muted,
}: {
  recording: Recording;
  muted?: boolean;
}) {
  const url = useMediaUrl(recording.id, "poster.jpg", recording.hasPoster);
  if (url && isMockUrl(url)) {
    return <MockPoster seed={recording.id} muted={muted} className="absolute inset-0" />;
  }
  if (url) {
    return (
      <img
        src={url}
        alt=""
        draggable={false}
        className={cn(
          "absolute inset-0 h-full w-full object-cover",
          muted && "brightness-[0.8] saturate-[0.8]",
        )}
      />
    );
  }
  return (
    <div className="absolute inset-0 flex items-center justify-center bg-[linear-gradient(150deg,#03110c_0%,#09251c_45%,#7c4203_80%,#a55704_100%)]">
      <div className="flex flex-col items-center gap-3 text-cream-100/35">
        <Logo className="h-12 w-12 opacity-60" />
        <span className="micro-label text-[9px]">Sonder Tide</span>
      </div>
    </div>
  );
}

function NeighborCard({
  recording,
  side,
  onClick,
}: {
  recording: Recording;
  side: "left" | "right";
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-label={`Select ${recording.title}`}
      onClick={onClick}
      className={cn(
        "group absolute top-1/2 z-0 h-[84%] w-[86%] -translate-y-1/2 overflow-hidden rounded-[26px] border border-cream-50/[0.1] bg-cocoa-900 text-left opacity-75 shadow-[0_26px_54px_-24px_rgba(1,8,5,0.65)] transition-all duration-300 hover:opacity-95",
        side === "left" ? "left-[-6.5%] -rotate-[3deg] hover:-rotate-[2deg]" : "right-[-6.5%] rotate-[3deg] hover:rotate-[2deg]",
      )}
    >
      <RecordingPoster recording={recording} muted />
      <div className="absolute inset-0 bg-ink-950/30" />
      <div className="absolute inset-x-0 bottom-0 h-1/2 bg-gradient-to-t from-ink-950/80 to-transparent" />
      <div className="absolute bottom-4 left-5 right-5">
        <div className="truncate text-[13px] font-medium text-cream-50/85">{recording.title}</div>
        <div className="mt-0.5 text-[10.5px] text-cream-100/45">
          {relativeDay(recording.createdAt)} · {formatDuration(recording.durationMs)}
        </div>
      </div>
    </button>
  );
}

function FocusedCard({
  recording,
  index,
  total,
  onOpen,
}: {
  recording: Recording;
  index: number;
  total: number;
  onOpen: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onOpen}
      aria-label={`Open ${recording.title}`}
      className="group relative block h-full w-full overflow-hidden rounded-[30px] border border-cream-50/[0.12] bg-cocoa-900 text-left shadow-[0_44px_88px_-30px_rgba(1,8,5,0.85)] transition-transform duration-300 focus-visible:outline-offset-4"
    >
      <div className="absolute inset-0 transition-transform duration-700 ease-out group-hover:scale-[1.025]">
        <RecordingPoster recording={recording} />
      </div>
      <div className="pointer-events-none absolute inset-x-0 top-0 h-[32%] bg-gradient-to-b from-ink-950/55 to-transparent" />
      <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[62%] bg-gradient-to-t from-ink-950/92 via-ink-950/48 to-transparent" />

      <div className="absolute left-5 top-5 flex items-center gap-2">
        <span className="flex h-7 items-center rounded-full border border-white/10 bg-ink-950/45 px-3 font-mono text-[9.5px] uppercase tracking-[0.12em] text-cream-100/75 backdrop-blur-md">
          Take {String(index + 1).padStart(2, "0")} / {String(total).padStart(2, "0")}
        </span>
        {recording.usedDemo && (
          <span className="flex h-7 items-center rounded-full border border-white/10 bg-ink-950/40 px-3 text-[10px] font-medium uppercase tracking-[0.1em] text-cream-100/55 backdrop-blur-md">
            Test scene
          </span>
        )}
      </div>

      <div className="absolute right-5 top-5">
        <StatusBadge recording={recording} />
      </div>

      <div className="absolute inset-x-6 bottom-5 flex items-end justify-between gap-5 sm:inset-x-7 sm:bottom-6">
        <div className="min-w-0">
          <h2 className="truncate text-[clamp(20px,2.1vw,28px)] font-semibold leading-tight tracking-[-0.03em] text-cream-50 text-shadow-soft">
            {recording.title}
          </h2>
          <div className="mt-2 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[11.5px] text-cream-100/55">
            <span>{relativeDay(recording.createdAt)}</span>
            <span className="h-1 w-1 rounded-full bg-cream-100/30" />
            <span>{formatResolution(recording)}</span>
            <span className="h-1 w-1 rounded-full bg-cream-100/30" />
            <span>{recording.fps} fps</span>
            <span className="h-1 w-1 rounded-full bg-cream-100/30" />
            <span>{recording.hasMicrophone ? "Voice" : "No microphone"}</span>
            <span className="h-1 w-1 rounded-full bg-cream-100/30" />
            <span className="font-mono tabular-nums">{formatDuration(recording.durationMs)}</span>
            <span className="hidden text-cream-100/30 sm:inline">· {formatDateTime(recording.createdAt)}</span>
          </div>
          {recording.error && (
            <p className="mt-2 line-clamp-1 text-[11.5px] text-coral-400">{recording.error}</p>
          )}
        </div>

        <span className="light-orb hidden h-11 w-11 shrink-0 sm:inline-flex">
          <ArrowUpRight size={18} strokeWidth={2.1} />
        </span>
      </div>
    </button>
  );
}

function GridView({
  recordings,
  onOpen,
  onCreate,
  onRename,
  onDelete,
  onReveal,
}: {
  recordings: Recording[];
  onOpen: (id: string) => void;
  onCreate: () => void;
  onRename: (recording: Recording) => void;
  onDelete: (recording: Recording) => void;
  onReveal: (recording: Recording) => void;
}) {
  return (
    <div className="custom-scrollbar mt-5 min-h-0 flex-1 overflow-y-auto pb-5 pr-1">
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
        {recordings.map((recording) => (
          <div
            key={recording.id}
            className="group relative overflow-hidden rounded-[24px] border border-cream-50/[0.09] bg-[linear-gradient(170deg,rgba(16,49,38,0.92),rgba(4,17,12,0.94))] shadow-[0_22px_48px_-26px_rgba(1,8,5,0.75)] transition-all duration-300 hover:-translate-y-0.5 hover:border-cream-50/[0.18]"
          >
            <button
              type="button"
              onClick={() => onOpen(recording.id)}
              aria-label={`Open ${recording.title}`}
              className="focus-ring block w-full text-left"
            >
              <div className="relative aspect-video w-full overflow-hidden">
                <RecordingPoster recording={recording} />
                <div className="absolute inset-0 bg-gradient-to-t from-ink-950/45 via-transparent to-transparent" />
                <div className="absolute left-3 top-3">
                  <StatusBadge recording={recording} />
                </div>
                <span className="absolute bottom-3 right-3 rounded-full border border-white/10 bg-ink-950/65 px-2.5 py-1 font-mono text-[10.5px] tabular-nums text-cream-50/90 backdrop-blur-md">
                  {formatDuration(recording.durationMs)}
                </span>
              </div>
              <div className="px-4 pb-4 pt-3.5">
                <h3 className="truncate text-[15px] font-semibold tracking-[-0.02em] text-cream-50">
                  {recording.title}
                </h3>
                <div className="mt-1.5 flex items-center gap-2 text-[11px] text-cream-100/42">
                  <span>{relativeDay(recording.createdAt)}</span>
                  <span className="h-1 w-1 rounded-full bg-cream-100/25" />
                  <span>{formatResolution(recording)}</span>
                  <span className="h-1 w-1 rounded-full bg-cream-100/25" />
                  <span>{recording.hasMicrophone ? "Voice" : "Silent"}</span>
                </div>
              </div>
            </button>
            <div className="flex items-center justify-end gap-0.5 border-t border-white/[0.06] px-2.5 py-2">
              <button
                type="button"
                onClick={() => onReveal(recording)}
                className="focus-ring inline-flex h-7 items-center gap-1.5 rounded-full px-2 text-[11px] text-cream-100/50 transition-colors hover:bg-white/[0.06] hover:text-cream-50"
              >
                <FolderOpen size={12} />
                Open folder
              </button>
              <button
                type="button"
                onClick={() => onRename(recording)}
                className="focus-ring inline-flex h-7 items-center gap-1.5 rounded-full px-2 text-[11px] text-cream-100/50 transition-colors hover:bg-white/[0.06] hover:text-cream-50"
              >
                <Pencil size={12} />
                Rename
              </button>
              <button
                type="button"
                onClick={() => onDelete(recording)}
                className="focus-ring inline-flex h-7 items-center gap-1.5 rounded-full px-2 text-[11px] text-cream-100/50 transition-colors hover:bg-coral-500/15 hover:text-coral-400"
              >
                <Trash2 size={12} />
                Delete
              </button>
            </div>
          </div>
        ))}

        <button
          type="button"
          onClick={onCreate}
          className="focus-ring group flex min-h-[220px] flex-col items-center justify-center gap-3 rounded-[24px] border border-dashed border-white/[0.12] bg-white/[0.02] text-cream-100/45 transition-colors hover:border-cream-100/25 hover:bg-white/[0.04] hover:text-cream-50"
        >
          <span className="flex h-11 w-11 items-center justify-center rounded-full border border-white/10 bg-white/[0.04] transition-transform group-hover:scale-105">
            <Plus size={18} />
          </span>
          <span className="text-[12.5px] font-medium">New recording</span>
        </button>
      </div>
    </div>
  );
}

function EmptyLibrary({ onCreate }: { onCreate: () => void }) {
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center">
      <motion.div
        initial={{ opacity: 0, y: 12 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ type: "spring", stiffness: 260, damping: 28 }}
        className="relative w-full max-w-[640px]"
      >
        <div
          aria-hidden="true"
          className="ghost-card-back absolute inset-x-10 -top-3 h-full rotate-[-1.5deg] rounded-[30px] opacity-60"
        />
        <div className="stage-frame relative overflow-hidden rounded-[30px] px-8 py-12 text-center sm:px-14 sm:py-14">
          <div className="pointer-events-none absolute -left-20 -top-24 h-72 w-72 rounded-full bg-[radial-gradient(closest-side,rgba(243,210,175,0.26),transparent)] blur-2xl" />
          <div className="pointer-events-none absolute -bottom-24 -right-16 h-72 w-72 rounded-full bg-[radial-gradient(closest-side,rgba(165,87,4,0.36),transparent)] blur-2xl" />
          <div className="relative mx-auto flex h-12 w-12 items-center justify-center rounded-full border border-cream-100/15 bg-white/[0.04] text-cream-100/75">
            <Logo className="h-8 w-8" />
          </div>
          <h2 className="relative mt-5 text-[26px] font-semibold leading-tight tracking-[-0.03em] text-cream-50">
            The library is quiet for now.
          </h2>
          <p className="relative mx-auto mt-3 max-w-[380px] text-[13px] leading-relaxed text-cream-100/50">
            Record your screen, camera, and voice. The finished take lands here with a transcript
            and stays on this device.
          </p>
          <button
            type="button"
            onClick={onCreate}
            className="primary-pill focus-ring relative mt-7 h-11 px-5 text-[13px]"
          >
            <Plus size={15} />
            Make a recording
          </button>
        </div>
      </motion.div>
    </div>
  );
}

function LibrarySkeleton() {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
      <div style={{ width: DECK_WIDTH }}>
        <div className="shimmer aspect-video w-full rounded-[30px] border border-white/[0.06]" />
        <div className="mt-5 flex justify-center">
          <div className="shimmer h-14 w-[330px] rounded-full" />
        </div>
      </div>
    </div>
  );
}
