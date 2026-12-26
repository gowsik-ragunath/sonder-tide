# Data Model, Commands, and Events

This is the contract between the Rust engine, SQLite, the Tauri shell, and the React UI. Keep
`crates/sonder-core/src/library/mod.rs`, `src-tauri/src/commands.rs`, and `src/lib/contracts.ts`
in sync when changing it.

## On-disk layout

```text
<app data dir>/                         Linux: ~/.local/share/com.sondertide.app
  library.db                            SQLite database (WAL mode)
  recordings/
    <recording-id>/                     uuid v4 simple string (32 hex chars)
      recording.part.mp4                fragmented MP4 while recording; temporary
      recording.part.ffmpeg.log          FFmpeg stderr for this session; temporary
      video.mp4                         final faststart H.264/AAC MP4
      video.captioned.mp4               video + mov_text subtitle track (when transcription succeeds)
      poster.jpg                        960-wide JPEG at ~0.6 s (when extraction succeeds)
      captions.vtt                      WebVTT sidecar (when transcription succeeds)
      transcript.json                   parsed transcript model (when transcription succeeds)
      detections.jsonl                  reserved for detection metadata (not written yet)
      audio.16k.wav                     temporary transcription input; removed after the pass
      transcript.raw.json               temporary whisper JSON output; removed after the pass
```

`<app data dir>` is resolved by Tauri's `app_data_dir()` from the bundle identifier
`com.sondertide.app`. The local media server never receives filesystem paths from the frontend;
it accepts a recording id and one of the whitelisted asset names.

## SQLite schema

```sql
CREATE TABLE IF NOT EXISTS recordings (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,              -- RFC 3339 UTC, millisecond precision
    updated_at TEXT NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    fps INTEGER NOT NULL,
    has_microphone INTEGER NOT NULL DEFAULT 0,
    used_demo INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,                  -- recording | finalizing | ready | error
    transcript_status TEXT NOT NULL DEFAULT 'pending',
                                           -- pending | running | ready | error | skipped
    error TEXT,                            -- recording-level error message
    transcript_error TEXT,                 -- transcription error message
    video_file TEXT,                       -- 'video.mp4' when present
    captioned_file TEXT,                   -- 'video.captioned.mp4' when present
    poster_file TEXT,                      -- 'poster.jpg' when present
    captions_file TEXT,                    -- 'captions.vtt' when present
    transcript_file TEXT                   -- 'transcript.json' when present
);

CREATE INDEX IF NOT EXISTS idx_recordings_created ON recordings(created_at DESC);
```

There is no migration framework yet. `CREATE TABLE IF NOT EXISTS` covers a fresh database. The
next schema change must add an explicit migration before release.

### Recording model

The API exposes `Recording` with camelCase fields:

| Field | Type | Notes |
|---|---|---|
| `id` | string | also the folder name |
| `title` | string | user renameable, max 160 chars, default `Recording · <Mon day, HH:MM>` |
| `createdAt`, `updatedAt` | ISO string | UTC |
| `durationMs` | number | from frames sent at 24 fps; 0 for a recovered file until re-probed |
| `width`, `height`, `fps` | number | output stage metadata |
| `hasMicrophone` | boolean | whether a microphone was enabled for the take |
| `usedDemo` | boolean | generated test sources were used |
| `status` | enum | lifecycle of the video file |
| `transcriptStatus` | enum | independent lifecycle of the caption pass |
| `error`, `transcriptError` | string or null | persisted user-facing failure text |
| `hasVideo`, `hasCaptioned`, `hasPoster`, `hasCaptions`, `hasTranscript` | boolean | derived from non-null file columns |

### Status transitions

```text
recording lifecycle

  (create row) recording
       │ stop: engine finalized
       ▼
   finalizing ── remux + poster succeeded ──> ready
       │
       └── remux failed / missing files ──> error

  recovery on startup:
       recording | finalizing ── part remuxed, or video exists ──> ready (or error)
```

For a recording without a microphone, `mark_video_ready` sets `transcript_status = skipped`.
Otherwise it sets `pending`.

```text
transcription lifecycle (only on a ready recording with hasMicrophone)

  pending ── job scheduled ──> running ── whisper + VTT + mux OK ──> ready
                                  │
                                  └── any step failed ──> error ── retry ──> running
```

Transcription failure never changes `status`; the video remains playable.

## Transcript model

`transcript.json` and the `Transcript` returned by `get_recording`:

```json
{
  "language": "en",
  "model": "base-q5_1",
  "segments": [
    { "startMs": 0, "endMs": 2560, "text": "Welcome to the build." }
  ],
  "text": "Welcome to the build."
}
```

- Parsed from local transcription `-oj` output. Segment offsets are milliseconds.
- `language` comes from `result.language`; `model` is derived from the model filename
  (`ggml-base-q5_1.bin` becomes `base-q5_1`, `ggml-base.bin` becomes `base`).
- WebVTT cues are generated from segments, numbered from 1, with `HH:MM:SS.mmm` timestamps.
  Empty segments are skipped.
- `video.captioned.mp4` is a stream-copy remux adding a `mov_text` subtitle track.

## Tauri commands

All commands return `Result<T, String>` except the two noted. Argument keys are camelCase on the
JavaScript side and snake_case in Rust (Tauri's default mapping). The only place JS calls these
is `src/lib/bridge.ts`.

| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `get_devices` | none | `DeviceLists` | Synchronous enumeration via capture adapters. Lists may be empty on permission failure. |
| `prepare_preview` | `config: RecordingConfig` | `PreviewInfo { sessionId, previewUrl }` | Cancels any non-recording session first. Returns before capture is necessarily ready. |
| `cancel_preview` | `sessionId` | nothing | Refuses an active recording. |
| `begin_recording` | `sessionId` | `Recording` | Creates the library row, then asks the engine to start FFmpeg. Marks the row error if the engine refuses. |
| `stop_recording` | `sessionId`, `language?` | `Recording` | Stops engine, remuxes, extracts poster, updates row, queues transcription when pending. `language` is a whisper language code or `auto`. |
| `list_recordings` | none | `Recording[]` | Newest first. |
| `get_recording` | `id` | `RecordingDetail { recording, transcript }` | `transcript` is null until ready. |
| `rename_recording` | `id`, `title` | `Recording` | Trims and limits title to 160 characters; rejects empty titles. |
| `delete_recording` | `id` | nothing | Refuses rows still in `recording` status. Removes folder then row. |
| `reveal_recording` | `id` | nothing | Opens the recording folder in the system file manager. Resolves the folder from the library row; on Windows/macOS the finished video is selected, on Linux the folder opens with `xdg-open`. |
| `retry_transcription` | `id`, `language?` | nothing | No-op if a job for the id is already queued or running; otherwise queues one. Jobs run one at a time. |
| `get_media_url` | `id`, `asset` | URL string | Validates the asset exists, then returns the tokenized loopback URL. |
| `get_app_info` | none | `AppInfo` | Version, OS, data dir, whisper binary/model discovery, active session flag. |

`RecordingConfig` (frontend and backend):

```ts
interface RecordingConfig {
  useDemo: boolean;
  screenSource: string | null;      // "display" or xcap monitor id; null = off
  cameraSource: string | null;      // camera index as string; null = off
  microphoneSource: string | null;  // microphone index as string; null = off
  resolution: "720p" | "1080p";
  quality: "compact" | "balanced" | "high";
  pipCorner: "topLeft" | "topRight" | "bottomLeft" | "bottomRight";
  detection: boolean;               // reserved; currently ignored
  transcriptionLanguage: "auto" | "en" | "es" | "fr" | "de" | "pt" | "it"
    | "hi" | "ja" | "zh" | "ko" | "ru" | "ar";
  screenCaptureMode: "display" | "window";
}
```

`screenCaptureMode: "window"` asks the Wayland screen-sharing portal for a single window.
Validation requires at least one of `screenSource` or `cameraSource` (even in demo mode).
With `useDemo` true, ids are ignored and whichever source toggles are non-null get generated
counterparts. Camera and microphone ids must parse as unsigned integers outside demo mode.

## Events

Emitted by the Tauri shell and consumed through the bridge.

### `engine://status`

Payload is `EngineStatus`, emitted from the engine callback:

```ts
interface EngineStatus {
  sessionId: string;
  phase: "starting" | "preview" | "recording" | "stopping" | "error" | "idle";
  elapsedMs: number;          // frames sent * 1000 / 30
  recordingId: string | null;
  level: number;              // 0..1 normalized microphone RMS (while recording)
  message: string | null;     // capture error note, if any
  hasScreen: boolean;
  hasCamera: boolean;
  hasMicrophone: boolean;
  screenReady: boolean;       // at least one frame arrived on this session
  cameraReady: boolean;
  frames: number;             // total encoded frames (fresh + repeated)
  freshFrames: number;        // ticks that composed a new stage image
  repeatedFrames: number;     // ticks filled with the previous frame to stay real-time
}
```

The event is global; the frontend ignores snapshots whose `sessionId` differs from its current
session. Snapshots are emitted at roughly 180 ms and on phase changes.

### `library://changed`

Payload `{ id?: string | null, reason: string, ids?: string[] }`. Emitted on recording start,
recording saved, rename, delete, transcription scheduling/completion, and startup recovery.
The frontend typically refetches the library or the current recording detail. Reasons currently
emitted: `recording-started`, `recording-saved`, `renamed`, `deleted`, `transcribing`,
`transcript-finished`, `recovered`.

## Local HTTP API

One server on `127.0.0.1:<ephemeral>` with a random 192-bit hex token, required as `?token=` on
every preview and media request. It is started in Tauri setup and stops with the process.

| Route | Purpose |
|---|---|
| `GET /health` | `{ "ok": true }`, used for smoke checks; no token |
| `WS /preview/:sessionId` | Binary JPEG frames (640x360) for that session; ignores frames from other sessions; closes cleanly |
| `GET /media/:recordingId/:asset` | Byte stream for whitelisted assets with `Range`, `Accept-Ranges`, `Content-Length`, `Content-Type`, `Cache-Control: no-store`, and `Access-Control-Allow-Origin: *` |

Range behavior: only single ranges are supported (`bytes=start-end`, `bytes=start-`, or
`bytes=-suffix`). Valid ranges get `206 Partial Content` and `Content-Range`; an unsatisfiable or
multi-range request gets `416 Range Not Satisfiable` with `Content-Range: bytes */total`.
Invalid tokens return `401`; unknown recordings or assets return `404`. Range parsing has unit
tests in `src-tauri/src/server.rs`.

## Browser mock bridge

`src/lib/bridge.ts` selects `createTauriBridge()` when `window.__TAURI_INTERNALS__` exists and
`createMockBridge()` otherwise. The mock keeps in-memory recordings (three seeded takes), emits
the same events, simulates preview and recording timelines, and returns `mock://` URLs. The UI
checks those URLs to render `MockPoster` and simulated playback instead of real media. This
bridge is a development and visual-review aid only; it never runs native code.

## Deletion and cancellation semantics

- Active preview: cancelling signals the session stop flag; no files exist yet.
- Active recording: cannot be cancelled through `cancel_preview`; the user must stop, which
  finalizes the video and navigates to its preview.
- Transcription in flight: deleting a row while its worker runs is possible today. The worker
  then fails to write its outputs and its error update affects no row. A cancellation registry
  for per-recording jobs is a pending hardening item.
- Deleting a recording removes the folder first, then the row. If folder removal fails the row is
  kept and the error is returned.
