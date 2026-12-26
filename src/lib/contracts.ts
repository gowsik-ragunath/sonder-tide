// Shared contract with the Rust backend. Field names mirror serde's
// `rename_all = "camelCase"` output in `crates/sonder-core`.

export type Resolution = "720p" | "1080p";
export type Quality = "compact" | "balanced" | "high";
export type PipCorner = "topLeft" | "topRight" | "bottomLeft" | "bottomRight";
export type ScreenCaptureMode = "display" | "window";
export type TranscriptionLanguage =
  | "auto"
  | "en"
  | "es"
  | "fr"
  | "de"
  | "pt"
  | "it"
  | "hi"
  | "ja"
  | "zh"
  | "ko"
  | "ru"
  | "ar";

export interface RecordingConfig {
  useDemo: boolean;
  screenSource: string | null;
  cameraSource: string | null;
  microphoneSource: string | null;
  resolution: Resolution;
  quality: Quality;
  pipCorner: PipCorner;
  detection: boolean;
  transcriptionLanguage: TranscriptionLanguage;
  screenCaptureMode: ScreenCaptureMode;
}

export interface SourceOption {
  id: string;
  label: string;
}

export interface DeviceLists {
  screens: SourceOption[];
  cameras: SourceOption[];
  microphones: SourceOption[];
  platform: string;
  screenHint: string;
}

export type EnginePhase =
  | "starting"
  | "preview"
  | "recording"
  | "stopping"
  | "error"
  | "idle";

export interface EngineStatus {
  sessionId: string;
  phase: EnginePhase;
  elapsedMs: number;
  recordingId: string | null;
  level: number;
  message: string | null;
  hasScreen: boolean;
  hasCamera: boolean;
  hasMicrophone: boolean;
  screenReady: boolean;
  cameraReady: boolean;
  frames: number;
  freshFrames: number;
  repeatedFrames: number;
}

export type RecordingStatus = "recording" | "finalizing" | "ready" | "error";
export type TranscriptStatus =
  | "pending"
  | "running"
  | "ready"
  | "error"
  | "skipped";

export interface Recording {
  id: string;
  title: string;
  createdAt: string;
  updatedAt: string;
  durationMs: number;
  width: number;
  height: number;
  fps: number;
  hasMicrophone: boolean;
  usedDemo: boolean;
  status: RecordingStatus;
  transcriptStatus: TranscriptStatus;
  error: string | null;
  transcriptError: string | null;
  hasVideo: boolean;
  hasCaptioned: boolean;
  hasPoster: boolean;
  hasCaptions: boolean;
  hasTranscript: boolean;
}

export interface TranscriptSegment {
  startMs: number;
  endMs: number;
  text: string;
}

export interface Transcript {
  language: string | null;
  model: string | null;
  segments: TranscriptSegment[];
  text: string;
}

export interface RecordingDetail {
  recording: Recording;
  transcript: Transcript | null;
}

export interface PreviewInfo {
  sessionId: string;
  previewUrl: string;
}

export interface AppInfo {
  version: string;
  platform: string;
  dataDir: string;
  whisperBinFound: boolean;
  whisperModelFound: boolean;
  transcriptionReady: boolean;
  hasActiveSession: boolean;
}

export interface LibraryChangedEvent {
  id?: string | null;
  reason?: string;
}

export type MediaAsset =
  | "video.mp4"
  | "video.captioned.mp4"
  | "poster.jpg"
  | "captions.vtt"
  | "transcript.json"
  | "detections.jsonl";

export interface AppBridge {
  readonly kind: "tauri" | "mock";
  getDevices(): Promise<DeviceLists>;
  preparePreview(config: RecordingConfig): Promise<PreviewInfo>;
  cancelPreview(sessionId: string): Promise<void>;
  beginRecording(sessionId: string): Promise<Recording>;
  stopRecording(sessionId: string, language?: string): Promise<Recording>;
  listRecordings(): Promise<Recording[]>;
  getRecording(id: string): Promise<RecordingDetail>;
  renameRecording(id: string, title: string): Promise<Recording>;
  deleteRecording(id: string): Promise<void>;
  revealRecording(id: string): Promise<void>;
  retryTranscription(id: string, language?: string): Promise<void>;
  getMediaUrl(id: string, asset: MediaAsset): Promise<string>;
  getAppInfo(): Promise<AppInfo>;
  onEngineStatus(handler: (status: EngineStatus) => void): Promise<() => void>;
  onLibraryChanged(
    handler: (event: LibraryChangedEvent) => void,
  ): Promise<() => void>;
}
