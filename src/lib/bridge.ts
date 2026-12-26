import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppBridge,
  AppInfo,
  DeviceLists,
  EngineStatus,
  LibraryChangedEvent,
  MediaAsset,
  PreviewInfo,
  Recording,
  RecordingConfig,
  RecordingDetail,
  Transcript,
  TranscriptSegment,
} from "./contracts";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function createTauriBridge(): AppBridge {
  return {
    kind: "tauri",
    getDevices: () => invoke<DeviceLists>("get_devices"),
    preparePreview: (config) => invoke<PreviewInfo>("prepare_preview", { config }),
    cancelPreview: (sessionId) => invoke<void>("cancel_preview", { sessionId }),
    beginRecording: (sessionId) => invoke<Recording>("begin_recording", { sessionId }),
    stopRecording: (sessionId, language) =>
      invoke<Recording>("stop_recording", { sessionId, language }),
    listRecordings: () => invoke<Recording[]>("list_recordings"),
    getRecording: (id) => invoke<RecordingDetail>("get_recording", { id }),
    renameRecording: (id, title) => invoke<Recording>("rename_recording", { id, title }),
    deleteRecording: (id) => invoke<void>("delete_recording", { id }),
    revealRecording: (id) => invoke<void>("reveal_recording", { id }),
    retryTranscription: (id, language) =>
      invoke<void>("retry_transcription", { id, language }),
    getMediaUrl: (id, asset) => invoke<string>("get_media_url", { id, asset }),
    getAppInfo: () => invoke<AppInfo>("get_app_info"),
    onEngineStatus: async (handler) => {
      const unlisten: UnlistenFn = await listen<EngineStatus>("engine://status", (event) =>
        handler(event.payload),
      );
      return () => unlisten();
    },
    onLibraryChanged: async (handler) => {
      const unlisten: UnlistenFn = await listen<LibraryChangedEvent>(
        "library://changed",
        (event) => handler(event.payload ?? {}),
      );
      return () => unlisten();
    },
  };
}

/* -------------------------------------------------------------------------- */
/*  Browser mock bridge                                                        */
/*  Lets the UI be developed and reviewed with `bun run dev` outside Tauri.    */
/*  It never touches real media; the Tauri build uses native capture.          */
/* -------------------------------------------------------------------------- */

const SAMPLE_TRANSCRIPT_TEXT: Array<[number, string]> = [
  [0, "Welcome to Sonder Tide. This is a generated transcript in the browser preview."],
  [1, "Everything you record stays on this device. No account, no upload."],
  [2, "Captions are written once after the recording stops, using whisper.cpp."],
  [3, "Keep the words that matter, or delete the take and try again."],
];

function mockTranscript(durationMs: number): Transcript {
  const weights = [0.26, 0.28, 0.25, 0.21];
  let cursor = 0;
  const segments: TranscriptSegment[] = SAMPLE_TRANSCRIPT_TEXT.map(([, text], index) => {
    const span = Math.round(durationMs * weights[index]);
    const segment = {
      startMs: cursor,
      endMs: cursor + span,
      text,
    };
    cursor += span;
    return segment;
  });
  return {
    language: "en",
    model: "base (demo)",
    segments,
    text: segments.map((segment) => segment.text).join(" "),
  };
}

function iso(msAgo: number): string {
  return new Date(Date.now() - msAgo).toISOString();
}

function createMockBridge(): AppBridge {
  let counter = 0;

  const seed: Recording[] = [
    {
      id: "seed-morning-tide",
      title: "Morning tide check-in",
      createdAt: iso(1000 * 60 * 48),
      updatedAt: iso(1000 * 60 * 46),
      durationMs: 102_000,
      width: 1920,
      height: 1080,
      fps: 24,
      hasMicrophone: true,
      usedDemo: true,
      status: "ready",
      transcriptStatus: "ready",
      error: null,
      transcriptError: null,
      hasVideo: true,
      hasCaptioned: true,
      hasPoster: true,
      hasCaptions: true,
      hasTranscript: true,
    },
    {
      id: "seed-library-deck",
      title: "Library deck walkthrough",
      createdAt: iso(1000 * 60 * 60 * 5 + 1000 * 60 * 14),
      updatedAt: iso(1000 * 60 * 60 * 5 + 1000 * 60 * 13),
      durationMs: 258_000,
      width: 1920,
      height: 1080,
      fps: 24,
      hasMicrophone: true,
      usedDemo: true,
      status: "ready",
      transcriptStatus: "ready",
      error: null,
      transcriptError: null,
      hasVideo: true,
      hasCaptioned: true,
      hasPoster: true,
      hasCaptions: true,
      hasTranscript: true,
    },
    {
      id: "seed-bug-repro",
      title: "Quick bug repro for the player",
      createdAt: iso(1000 * 60 * 60 * 26),
      updatedAt: iso(1000 * 60 * 60 * 26),
      durationMs: 37_000,
      width: 1280,
      height: 720,
      fps: 24,
      hasMicrophone: false,
      usedDemo: true,
      status: "ready",
      transcriptStatus: "skipped",
      error: null,
      transcriptError: null,
      hasVideo: true,
      hasCaptioned: false,
      hasPoster: true,
      hasCaptions: false,
      hasTranscript: false,
    },
  ];
  let recordings: Recording[] = seed.map((item) => ({ ...item }));
  const transcripts = new Map<string, Transcript>(
    seed
      .filter((item) => item.hasTranscript)
      .map((item) => [item.id, mockTranscript(item.durationMs)]),
  );

  const statusListeners = new Set<(status: EngineStatus) => void>();
  const libraryListeners = new Set<(event: LibraryChangedEvent) => void>();

  let session: {
    id: string;
    config: RecordingConfig;
    startedAt: number;
    recordingId: string | null;
    previewTimer: number | null;
    recordTimer: number | null;
  } | null = null;

  const emptyStatus = (sessionId: string): EngineStatus => ({
    sessionId,
    phase: "idle",
    elapsedMs: 0,
    recordingId: null,
    level: 0,
    message: null,
    hasScreen: false,
    hasCamera: false,
    hasMicrophone: false,
    screenReady: false,
    cameraReady: false,
    frames: 0,
    freshFrames: 0,
    repeatedFrames: 0,
  });

  const emitStatus = (status: EngineStatus) => {
    for (const listener of statusListeners) listener(status);
  };

  const emitLibrary = (event: LibraryChangedEvent) => {
    for (const listener of libraryListeners) listener(event);
  };

  const statusFor = (phase: EngineStatus["phase"], overrides: Partial<EngineStatus> = {}) => {
    if (!session) return null;
    const elapsed = session.recordingId ? Date.now() - session.startedAt : 0;
    const frames = Math.floor(elapsed / (1000 / 24));
    const base: EngineStatus = {
      sessionId: session.id,
      phase,
      elapsedMs: elapsed,
      recordingId: session.recordingId,
      level: session.config.microphoneSource
        ? Math.min(0.72, 0.16 + Math.abs(Math.sin(elapsed / 340)) * 0.32)
        : 0,
      message: null,
      hasScreen: Boolean(session.config.screenSource),
      hasCamera: Boolean(session.config.cameraSource),
      hasMicrophone: Boolean(session.config.microphoneSource),
      screenReady: Boolean(session.config.screenSource),
      cameraReady: Boolean(session.config.cameraSource),
      frames,
      freshFrames: frames,
      repeatedFrames: 0,
      ...overrides,
    };
    return base;
  };

  const patchRecording = (id: string, patch: Partial<Recording>): Recording => {
    let updated: Recording | null = null;
    recordings = recordings.map((item) => {
      if (item.id !== id) return item;
      updated = { ...item, ...patch, updatedAt: new Date().toISOString() };
      return updated;
    });
    if (!updated) throw new Error("Recording not found");
    return updated;
  };

  const clearSessionTimers = () => {
    if (!session) return;
    if (session.previewTimer !== null) window.clearInterval(session.previewTimer);
    if (session.recordTimer !== null) window.clearInterval(session.recordTimer);
  };

  const cancelSession = () => {
    clearSessionTimers();
    session = null;
  };

  const finishMockTranscription = (id: string) => {
    window.setTimeout(() => {
      const recording = recordings.find((item) => item.id === id);
      if (!recording) return;
      transcripts.set(id, mockTranscript(Math.max(6_000, recording.durationMs)));
      patchRecording(id, {
        transcriptStatus: "ready",
        transcriptError: null,
        hasTranscript: true,
        hasCaptions: true,
        hasCaptioned: true,
      });
      emitLibrary({ id, reason: "transcript-finished" });
    }, 3200);
  };

  return {
    kind: "mock",
    async getDevices() {
      return {
        screens: [
          { id: "display", label: "Entire display" },
          { id: "display-2", label: "Studio display · 2560×1440" },
        ],
        cameras: [
          { id: "0", label: "FaceTime HD Camera" },
          { id: "1", label: "Studio Camera" },
        ],
        microphones: [
          { id: "0", label: "MacBook Microphone" },
          { id: "1", label: "Desk Mic" },
        ],
        platform: "mock",
        screenHint:
          "Browser preview mode draws a test scene. Run the Tauri app to capture real displays and devices.",
      } satisfies DeviceLists;
    },
    async preparePreview(config) {
      if (!config.screenSource && !config.cameraSource) {
        throw new Error("Choose a screen or a camera before recording.");
      }
      cancelSession();
      counter += 1;
      const id = `mock-preview-${counter}`;
      session = {
        id,
        config,
        startedAt: 0,
        recordingId: null,
        previewTimer: null,
        recordTimer: null,
      };
      const first = statusFor("starting");
      if (first) emitStatus(first);
      window.setTimeout(() => {
        if (!session || session.id !== id) return;
        const previewStatus = statusFor("preview");
        if (previewStatus) emitStatus(previewStatus);
      }, 160);
      return { sessionId: id, previewUrl: "mock://preview" } satisfies PreviewInfo;
    },
    async cancelPreview(sessionId) {
      if (session?.id !== sessionId) return;
      const idle = emptyStatus(sessionId);
      cancelSession();
      emitStatus(idle);
    },
    async beginRecording(sessionId) {
      if (!session || session.id !== sessionId) {
        throw new Error("The preview session has ended.");
      }
      const id = `mock-${++counter}-${Date.now()}`;
      const config = session.config;
      const [width, height] = config.resolution === "1080p" ? [1920, 1080] : [1280, 720];
      const created: Recording = {
        id,
        title: "Untitled recording",
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
        durationMs: 0,
        width,
        height,
        fps: 24,
        hasMicrophone: Boolean(config.microphoneSource),
        usedDemo: true,
        status: "recording",
        transcriptStatus: config.microphoneSource ? "pending" : "skipped",
        error: null,
        transcriptError: null,
        hasVideo: false,
        hasCaptioned: false,
        hasPoster: false,
        hasCaptions: false,
        hasTranscript: false,
      };
      recordings = [created, ...recordings];
      emitLibrary({ id, reason: "recording-started" });
      session.recordingId = id;
      session.startedAt = Date.now();
      const tick = () => {
        if (!session || session.recordingId !== id) return;
        const status = statusFor("recording");
        if (status) emitStatus(status);
      };
      tick();
      session.recordTimer = window.setInterval(tick, 100);
      return { ...created };
    },
    async stopRecording(sessionId, _language) {
      if (!session || session.id !== sessionId || !session.recordingId) {
        throw new Error("The session is not recording.");
      }
      const { recordingId, startedAt, config } = session;
      const durationMs = Math.max(1800, Date.now() - startedAt);
      const stopping = statusFor("stopping");
      if (stopping) emitStatus(stopping);
      clearSessionTimers();
      await new Promise((resolve) => window.setTimeout(resolve, 550));
      const updated = patchRecording(recordingId, {
        title: `Recording · ${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`,
        durationMs,
        status: "ready",
        hasVideo: true,
        hasPoster: true,
        hasCaptioned: false,
        transcriptStatus: config.microphoneSource ? "pending" : "skipped",
      });
      const idle = emptyStatus(sessionId);
      cancelSession();
      emitStatus(idle);
      emitLibrary({ id: recordingId, reason: "recording-saved" });
      if (updated.transcriptStatus === "pending") {
        window.setTimeout(() => {
          const exists = recordings.find((item) => item.id === recordingId);
          if (!exists) return;
          patchRecording(recordingId, { transcriptStatus: "running" });
          emitLibrary({ id: recordingId, reason: "transcribing" });
          finishMockTranscription(recordingId);
        }, 700);
      }
      return { ...updated };
    },
    async listRecordings() {
      return recordings.map((item) => ({ ...item }));
    },
    async getRecording(id) {
      const recording = recordings.find((item) => item.id === id);
      if (!recording) throw new Error("Recording not found");
      return {
        recording: { ...recording },
        transcript: transcripts.get(id) ?? null,
      } satisfies RecordingDetail;
    },
    async renameRecording(id, title) {
      const trimmed = title.trim();
      if (!trimmed) throw new Error("A recording title cannot be empty.");
      const updated = patchRecording(id, { title: trimmed });
      emitLibrary({ id, reason: "renamed" });
      return { ...updated };
    },
    async deleteRecording(id) {
      recordings = recordings.filter((item) => item.id !== id);
      transcripts.delete(id);
      emitLibrary({ id, reason: "deleted" });
    },
    async revealRecording(_id) {
      // The browser mock has no folder to open. The UI shows an explanatory
      // notice instead of calling this in mock mode.
    },
    async retryTranscription(id, _language) {
      const recording = recordings.find((item) => item.id === id);
      if (!recording) throw new Error("Recording not found");
      patchRecording(id, { transcriptStatus: "running", transcriptError: null });
      emitLibrary({ id, reason: "transcribing" });
      finishMockTranscription(id);
    },
    async getMediaUrl(id, asset: MediaAsset) {
      if (!recordings.some((item) => item.id === id)) throw new Error("Media not found");
      return `mock://${asset}/${id}`;
    },
    async getAppInfo() {
      return {
        version: "0.1.10 · browser preview",
        platform: "mock",
        dataDir: "Browser mock library",
        whisperBinFound: true,
        whisperModelFound: true,
        transcriptionReady: true,
        hasActiveSession: false,
      } satisfies AppInfo;
    },
    async onEngineStatus(handler) {
      statusListeners.add(handler);
      return () => statusListeners.delete(handler);
    },
    async onLibraryChanged(handler) {
      libraryListeners.add(handler);
      return () => libraryListeners.delete(handler);
    },
  };
}

export const bridge: AppBridge = isTauriRuntime() ? createTauriBridge() : createMockBridge();

/** True for placeholder URLs minted by the browser mock bridge. */
export function isMockUrl(url: string | null | undefined): boolean {
  return Boolean(url && url.startsWith("mock://"));
}
