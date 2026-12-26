# Architecture

Status: implemented foundation (2026-12-25). See the build plan for milestone status.

Sonder Tide is split into three layers with one-way dependencies:

```text
React UI (src/)  ──invoke/listen──>  Tauri shell (src-tauri)  ──Rust calls──>  sonder-core (crates/sonder-core)
      │                                      │                                      │
      └──WebSocket (preview)─────────────────┴──HTTP Range (video)──> 127.0.0.1 server
                                                                                   │
                                                       xcap / FFmpeg / cpal / local transcription / SQLite
```

The UI never talks to devices, FFmpeg, local transcription, or the filesystem directly. `sonder-core` has
no Tauri dependency, so every engine behavior can be tested headlessly with generated sources.
`src-tauri` translates commands, owns the loopback server, schedules transcription, and emits
events.

## Why a native engine

The initial plan considered `MediaRecorder` plus a WebView canvas compositor, which is the
shortest path where a single Chromium webview is guaranteed. The approved v1 must record reliably
on Windows, macOS, and Linux, where WebView2, WKWebView, and WebKitGTK have different screen
capture, permission, and background-rendering behavior. Moving capture, composition, and encoding
into Rust removes that dependency. A side effect is that 10s/30s MediaRecorder chunk jobs are no
longer needed: FFmpeg encodes continuously during recording, and captions run once after stop.

See [ADR 0001](adr/0001-native-rust-capture-engine.md) and
[ADR 0003](adr/0003-final-only-captions.md).

## Core components

### Capture (`crates/sonder-core/src/capture/`)

- `screen.rs`: `xcap::Monitor` + `video_recorder()` for displays. On Linux this is Wayland native
  or portal-backed capture with X11 fallback; on macOS ScreenCaptureKit; on Windows Windows
  Graphics Capture/DXGI. It returns RGBA frames.
- `camera/`: on Linux, capture is FFmpeg over V4L2 only, for every camera (ADR 0004). Device
  listing scans `/dev/video*`, reads human names from sysfs, and keeps only nodes that ffprobe
  can open as a capture stream; idle output-only loopback sinks are hidden. Opening a camera tries
  FFmpeg input preferences in order (MJPEG 1280x720, YUYV 1280x720, any format 1280x720, then the
  device's current format) using an ffprobe preflight with a 2.5 s timeout. The first successful
  attempt is used for capture; FFmpeg emits RGBA at 24 fps, scaled and center-cropped to the PiP size when a screen is present, or capped at 1280x720 in camera-only mode.
  Windows and macOS keep the nokhwa adapter (`nokhwa_backend.rs`) until FFmpeg device enumeration
  for DirectShow and AVFoundation can be verified on real hardware; nokhwa is not a Linux
  dependency.
- `microphone.rs`: `cpal` default input stream, converted to mono `f32` at the device's native
  sample rate.
- `synthetic.rs`: deterministic animated screen/camera scenes and a soft two-tone microphone
  signal. Used by the Test toolbar toggle, browser mock scene, and automated tests.
- `slots.rs`: `FrameSlot` keeps only the latest complete frame per source. `AudioSlot` is a
  bounded ring buffer; pulling more samples than available pads with silence.

Capture workers are intentionally small: they publish and exit when the runtime's stop flag is
set. They never wait on encoding or transcription.

### Engine (`crates/sonder-core/src/engine/mod.rs`)

`EngineManager` owns zero or one live session. A session starts in preview mode and can later be
promoted to a recording without reopening devices:

```text
prepare_preview(config) -> session_id
    capture workers start
    compositor loop runs at ~15 fps (66 ms tick)
    preview JPEG frames are published
    status events: Starting -> Preview

begin_recording(session_id, recording_id, part_path)
    requires configured video sources to be ready and no capture error
    starts FfmpegEncoder
    resets AudioSlot
    status: Recording

stop_recording(session_id)
    stops capture workers
    drops encoder inputs, waits for FFmpeg to finalize the fragmented MP4
    returns { recording_id, part_path, duration_ms, frames, width, height, fps }
    status: Stopping
```

The session loop handles commands through an mpsc receiver between ticks. A single tick:
1. reads the latest screen and camera slots,
2. composes the stage and encodes a JPEG preview when due,
3. if recording, sends the NV12 stage to FFmpeg and pulls exactly the next slice of microphone
   samples for that frame index, padding with silence if the microphone is late.

The engine emits `EngineStatus` snapshots at roughly 180 ms intervals outside recording and once
per second while recording, and on phase changes. The Tauri shell maps them to the
`engine://status` event. `elapsed_ms` is derived from frames sent at 24 fps, not wall-clock time,
so the timer matches the encoded file even when the machine is slow.

The frontend state machine lives in `src/features/recorder/useRecorderController.ts`:

```text
idle ──prepare──> preparing ──> preview ──begin──> arming ──> recording ──stop──> stopping ──> navigate to preview
  ▲                  │             │                  │            │
  └──── edit config / stop preview ┴──── error <─────┴────────────┘
```

`arming` is the "Record was pressed; wait for real sources to deliver a first frame" state. The
record button starts a fresh preview when none exists, waits until the engine reports the
selected sources ready, and only then calls `begin_recording`. On Wayland this is what allows the
system screen picker to be answered before the encoder starts.

### Compositor (`crates/sonder-core/src/compose/mod.rs`)

CPU-only in this build, behind a simple API:

```rust
compositor.composite(screen, camera, camera_enabled, pip_corner, &boxes) -> &[u8] // RGBA stage
compositor.preview_jpeg(72) -> &[u8]                                              // 640x360 JPEG
compositor.nv12() -> &[u8]                                                        // BT.709 limited NV12
```

- Canvas is fixed to the configured output size (1280x720 or 1920x1080), 16:9.
- Background: generated deep-green (#09251c) to burnt-orange (#a55704) gradient with a peach
  soft glow, vignette, deterministic grain, and tide arcs. Colors follow the Color Hunt palette
  #09251c, #a55704, #f3d2af, #f8eadc. Generated once per session.
- Screen + camera: screen is contained in an inset rounded card with shadow and hairline stroke;
  camera is a rounded, bordered picture-in-picture at 22.8% of stage width, inset from the chosen
  corner.
- Screen only: screen is contained edge to edge (16:9 fills the stage; other aspect ratios get
  background letterboxing).
- Camera only: camera covers the stage with a center crop.
- `OverlayBox` entries (normalized stage coordinates) draw a colored rounded outline and accent
  tab. This is the rendering hook for the pending detection worker; the worker itself is not built
  yet.
- Resizing uses `fast_image_resize` (bilinear convolution). Round-corner coverage is computed per
  pixel only in corner regions.
- NV12 conversion is integer BT.709 limited-range (black Y=16, white Y=235, neutral chroma 128).

At 1080p a frame is 1920x1080 RGBA for composition and 3.1 MB NV12 for the encoder. The CPU
budget is dominated by compositing, JPEG preview, NV12 conversion, and FFmpeg encoding. If the
Phase 6 soak test shows the need, the compositor can move to `wgpu` behind the same engine API.

### Encoder (`crates/sonder-core/src/encode/mod.rs`)

`FfmpegEncoder` starts one FFmpeg process. Rust binds two loopback TCP listeners, passes their
ports to FFmpeg as `tcp://127.0.0.1:<port>` inputs, then spawns two writer threads that accept
FFmpeg's connections and copy frame/audio chunks from bounded channels. See
[capture-pipeline.md](capture-pipeline.md) for the exact arguments and failure semantics.

Finalization helper functions:

- `remux_faststart`: `-c copy -movflags +faststart -fflags +genpts` for normal and recovered parts.
- `extract_poster`: JPEG at 0.6 s, width 960.
- `extract_transcription_audio`: 16 kHz mono `pcm_s16le` WAV.
- `attach_subtitles`: copies video and audio, adds WebVTT as `mov_text`.

### Library (`crates/sonder-core/src/library/mod.rs`)

SQLite at `<app data>/library.db` (WAL mode, bundled rusqlite). Media folders live under
`<app data>/recordings/<id>/`. The schema, row fields, and file names are documented in
[data-model.md](data-model.md).

### Transcription (`crates/sonder-core/src/transcript/mod.rs`)

Final-only. A job extracts 16 kHz WAV from `video.mp4`, invokes local transcription once on the full
track, parses `-oj` JSON (`transcription[].offsets.from/to` with timestamp fallback), writes
`transcript.json` and `captions.vtt`, and soft-muxes `video.captioned.mp4`. Errors are stored on
the row (`transcript_status = error`, `transcript_error`) and the video stays playable.

Transcription uses a quantized multilingual base model (`ggml-base-q5_1.bin`) by default, with
larger and smaller models still discoverable. Decoding uses greedy settings (`-bs 1 -bo 1`) for
speed, and threads are capped at four. The spoken language defaults to `auto`; choosing a
specific language in the recorder toolbar skips whisper's language-detection pass.
`SONDER_WHISPER_LANGUAGE` overrides both. The Tauri layer deduplicates jobs by recording id and
feeds a single FIFO worker thread, so only one whisper process runs at a time.

### Tauri shell (`src-tauri/src/`)

- `lib.rs`: setup, state construction, recovery pass, generated command list, one window.
- `commands.rs`: 12 thin commands, event emission, transcription queue submission.
- `server.rs`: Axum server on an ephemeral 127.0.0.1 port. `/health`, `/preview/:session`
  WebSocket (binary JPEG frames, subscription filtered by session id), and `/media/:id/:asset`
  with manual single-range support. Every request checks the per-run token before doing work.
- `state.rs`: `Arc<Recorder>`, `ServerInfo`, and the set of recording ids with a transcription job.

Window configuration is frameless (`decorations: false`) with a custom title bar in React. The
capability file allows only core window operations used by the UI (minimize, toggle maximize,
close, drag, read maximize state). No shell or filesystem permissions are exposed to JavaScript.

## Data flow

### Preview

```text
devices -> CaptureRuntime workers -> FrameSlot / AudioSlot
                                        │
                                 engine tick (15 fps preview)
                                        │
              composite RGBA -> 640x360 JPEG -> preview callback
                                        │
                         broadcast channel -> WebSocket -> UI canvas
```

The WebSocket sends only binary JPEG messages. The frontend decodes with `createImageBitmap` and
draws to a 16:9 canvas. Dropping preview frames is harmless; there is no queue beyond the
broadcast channel's small ring.

### Recording

```text
engine tick (24 fps)
  screen + camera -> composite -> RGBA stage -> NV12 -> video TCP writer -> FFmpeg -> recording.part.mp4
  audio ring -> exact sample slice -> f32le -> audio TCP writer -> FFmpeg
  recording hides preview: no preview JPEG or stage copy
```

After the last frame and sample are sent, `stop_recording` closes both TCP writers, waits for
FFmpeg to exit (20 s timeout), then the service remuxes `recording.part.mp4` to `video.mp4`,
extracts `poster.jpg`, updates the row to `ready`, and removes the part and encoder log.
`video.mp4` is served over the Range endpoint.

### Recovery

On startup, the Tauri setup calls `Recorder::recover_interrupted()`. Rows in `recording` or
`finalizing` state are revisited: an existing `recording.part.mp4` is remuxed into `video.mp4`, a
poster is extracted if possible, and the row becomes `ready` (transcript pending or skipped
according to microphone use). If neither the part nor a video exists, the row is marked `error`
with a clear message. Recovered rows are not automatically transcribed; the user can open the
take and retry from the transcript panel.

## Security and privacy

- All processing is local. There are no HTTP clients or analytics in the app.
- The local server binds `127.0.0.1` on an ephemeral port and uses a 192-bit random token generated
  per launch. Paths are never accepted from the client: recording ids are looked up in SQLite and
  asset names are compared against a fixed whitelist.
- WebView CSP restricts scripts to self and allows local HTTP/WebSocket traffic only to
  `127.0.0.1` (plus Vite HMR in dev). `devCsp` is separate from production CSP.
- Deletion requires confirmation in the UI, removes the folder, then removes the row. A recording
  whose status is still `recording` cannot be deleted.
- The frontend sandbox has no shell permission; FFmpeg and local transcription are only ever spawned by
  Rust with argument arrays, never through a shell.

## Known limitations and pending work

- Detection worker/UI, thumbnails for recovered recordings,
  pre-roll buffering before the first encoded tick, and clean shutdown of active capture when the
  window closes are still to do.
- SQLite schema creation uses `CREATE TABLE IF NOT EXISTS` for a fresh database. There is no
  migration for databases created by earlier development builds (none were shipped).
- Single active session, single display, no per-window capture except what a Wayland portal
  picker returns, no system audio, no pause/resume, no editing.
- See [platform-support.md](platform-support.md) for verification status per OS.
