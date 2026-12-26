# Sonder Tide v1 Build Plan

Status: approved, in progress
Last updated: 2026-12-25

Sonder Tide is a local-first desktop recorder for screen, camera, and microphone, with
post-recording transcription and a browsable library. The product name and visual direction
come from the warm, editorial feel of the Dribbble reference clip (a large rounded card,
neighboring cards behind it, a dark floating pill toolbar, and a cream circular action button).
The visual identity uses the Color Hunt palette #09251c (deep green), #a55704 (burnt orange),
#f3d2af (peach), and #f8eadc (cream) across the UI, generated scenes, and app icon.

## Locked decisions

| Topic | Decision |
|---|---|
| Platforms | Windows, macOS, and Linux must record reliably in v1. |
| Audio | Microphone only. No system or desktop audio. |
| Captions | Final-only. No provisional or live transcription during recording. |
| Output | H.264/AAC MP4, 720p or 1080p at 24 fps. |
| Capture | Native Rust capture and composition. The WebView is not the capture engine. |
| Encoding | FFmpeg sidecar receives raw video and PCM while recording and writes a fragmented MP4. |
| Transcription | local transcription sidecar runs once after the video is assembled. |
| Detection | Optional face and common-object boxes, drawn natively so they appear in preview and recording. |
| UI | React, TypeScript, Vite, Tailwind CSS v4, Tauri 2. |
| Local only | No accounts, cloud sync, telemetry, or uploads. |

## Why the architecture is native

`MediaRecorder`, `getDisplayMedia`, and canvas compositing do not behave consistently across
WebView2, WKWebView, and WebKitGTK. Reliable recording on all three therefore needs native
capture, native composition, and native encoding. Tauri remains the window shell and UI host.

Native encoding also removes the original need for 10s/30s MediaRecorder chunks. One live
FFmpeg process encodes as the recording happens. A fragmented MP4 gives crash recovery; the
finished file is remuxed to a faststart MP4 without re-encoding. Transcription is one final
pass, so chunk boundaries can never damage captions.

## Engine design

```text
Display capture ─┐
Camera capture  ─┼─> frame slots ─> compositor ─> RGBA frames ─┬─> NV12 ─> FFmpeg ─> recording.part.mp4
Microphone      ─┘                      │  ▲                   └─> JPEG preview ─> WebSocket ─> UI canvas
                                        │  └─ detection boxes
                                        └─> sampled frames ─> detection worker
Audio timeline ─> 48 kHz mono f32 ─────────────────────────────> FFmpeg
```

### Capture adapters

- One `CaptureBackend` boundary exposes displays, cameras, microphones, and permission state.
- Phase 0 evaluated maintained cross-platform crates before hand-writing OS code. The current
  implementation uses `xcap` for display capture (Wayland, X11, Windows Graphics Capture/DXGI,
  ScreenCaptureKit), FFmpeg over V4L2 for every camera on Linux, `nokhwa` for cameras on Windows
  and macOS until their FFmpeg enumeration paths are verified, and `cpal` for microphones. Each
  sits behind the backend boundary so a platform-specific replacement does not touch the engine.
  See ADRs 0001 and 0004.
- Capture callbacks only publish into fixed-size frame slots. They never scale, encode, save
  files, or run detection.
- Displays are the recording target in v1. Window capture is handled only when a Linux portal
  picker offers it.

### Timeline and composition

- A master monotonic clock emits exactly 30 output frames per second and pulls exactly 1,600
  microphone samples per frame (48 kHz).
- Missing video frames hold the latest frame. Missing audio is filled with silence. The encoder
  never sees timestamp gaps.
- A short pre-roll fills the capture slots before the recording clock starts.
- The compositor is pure Rust behind a `Compositor` interface. V1 composites on the CPU with
  SIMD resizing. A GPU implementation can replace it if benchmarks require one.
- Layouts: screen only, camera only, or screen with a camera picture-in-picture in a chosen
  corner. Output is fixed once recording begins.
- Preview frames are 640x360 JPEG at roughly 10 to 12 fps and are published through a
  token-protected loopback WebSocket. The WebView paints them onto a canvas.

### Encoder

- FFmpeg reads raw NV12 video and `f32le` audio from two loopback TCP inputs created by Rust.
  Loopback TCP is used instead of named pipes because it behaves the same on all three systems.
- Input is continuous and timestamp-free. Sync comes from the timeline producing exact video
  frame and audio sample counts, not from wall-clock arrival.
- Video encoder selection probes hardware H.264 encoders (NVENC, QSV, VAAPI, AMF, VideoToolbox,
  Media Foundation) with a short real encode and falls back to libx264 only when none works.
  `SONDER_VIDEO_ENCODER` overrides the choice; set `libx264` to force software.
- FFmpeg writes `recording.part.mp4` with `frag_keyframe+empty_moov+default_base_moof`.
- On stop, FFmpeg exits, then a stream-copy remux produces `video.mp4` with faststart enabled.
- On startup, interrupted `recording.part.mp4` files are remuxed for recovery.

### Transcription and subtitles

- local transcription runs once on 16 kHz mono audio extracted from `video.mp4`.
- Output is `transcript.json` and `captions.vtt`. FFmpeg soft-muxes captions into
  `video.captioned.mp4`.
- The in-app player uses transcript rows and the VTT sidecar. Burned-in captions are an export
  operation, not the default.
- If the whisper tool or model is unavailable, the recording still finishes and the UI shows a
  clear, retryable transcription error.

### Detection

- ONNX Runtime (`ort`) runs a lightweight face detector (YuNet) on camera frames and a
  permissively licensed object detector (YOLOX-Nano or similar) on sampled composite frames.
- Detection runs at 2 to 3 fps, skips frames under load, and never blocks composition or encoding.
- Boxes are mapped into stage coordinates and drawn by the compositor. They can be disabled, or
  enabled for preview and recording together.
- A missing or failed model disables boxes and reports the issue; recording continues.

### Storage and playback

Each recording has a folder under the app data directory and a SQLite row:

```text
recordings/<id>/
  recording.part.mp4   temporary, crash-recoverable fragment stream
  video.mp4            final playable video
  video.captioned.mp4  created after transcription
  poster.jpg
  captions.vtt
  transcript.json
  detections.jsonl
```

The Rust loopback server serves final files with HTTP Range support and an application token.
Deleting a recording removes the row and folder and cancels unfinished jobs for that recording.

## Milestones

Milestone status at the end of the first build session:

0. **Platform and engine spikes. Done on Linux; pending on Windows and macOS.** `xcap` replaced
   `scap` after a `libspa 0.8` binding build failure (ADR 0001). Synthetic and real Linux paths
   were exercised; see the build log below.
1. **Foundation. Done.** Workspace, Tauri shell, React design system, typed bridge, SQLite
   library, loopback server, command/event contracts, docs, and automated checks are in place.
2. **Vertical slice. Done.** Generated screen/camera/microphone sources, CPU compositor, JPEG
   preview, FFmpeg encoder, remux, poster, library listing, preview player, and recorder page
   are verified end-to-end by `tests/demo_recording.rs`.
3. **Real capture backends. Implemented; Linux verified for display and camera preview;
   microphone capture and Windows/macOS verification pending.** Display via `xcap`, camera via
   FFmpeg/V4L2 only on Linux (ADR 0004; no nokhwa dependency), and microphone via `cpal`.
   Windows and macOS still use nokhwa for cameras until FFmpeg enumeration is verified there.
   Real display preview and real camera previews (YUYV and YU12 1080p virtual cameras) were run
   in the Tauri app on KDE Wayland. Real microphone audio has not been recorded yet. Windows and
   macOS are unbuilt.
4. **Transcript and subtitles. Done for the implemented path.** Final-only local transcription pass,
   WebVTT sidecar, soft-muxed captioned MP4, transcript rail states, retry, missing-tool error,
   skipped no-mic state, and `scripts/setup-whisper` installers. Verified by the real-speech
   integration test and by a real Tauri demo take. Burned-in subtitle export is not built.
5. **Detection. Not started.** `OverlayBox` drawing and normalized coordinates are ready in the
   compositor; the ONNX worker, model pack, and UI toggles remain.
6. **Hardening and packaging. Partially started.** Recovery remux, Range server, unit and
   integration tests, browser and real-app UI review, and documentation exist. Pending: soak
   tests, microphone/display unplug handling, close-window confirmation, encoder watchdog and
   auto-selection, macOS permission keys, CI, signed bundles, and the real-hardware matrix.

## Out of scope for v1

System audio, multiple simultaneous recordings, pause and resume, live or provisional captions,
cloud sync, an editor, per-window capture on Windows and macOS, 4K60, custom-trained models,
and mobile.

## Prerequisites and risks

- Real Windows and macOS test machines are required before either platform can be called
  verified. CI can compile and run synthetic tests, but capture permission dialogs and device
  behavior need desktop sessions.
- macOS screen recording permission can require an app relaunch. Signing, hardened runtime
  entitlements, and notarization are required for distribution.
- Linux scope is GNOME and KDE Wayland plus X11. Other compositors and sandboxed package formats
  come later.
- FFmpeg encoder and codec choices affect distribution obligations. ONNX Runtime and model files
  add packaging size and their own licenses.
- A slow encoder cannot be fixed by dropping frames without breaking the contract. The health
  monitor must report lag and the UI must offer a lower resolution or quality next time.

## Build log

- 2026-12-25: Plan approved. Workspace, plan docs, and foundation started.
- 2026-12-25: Engine, library, transcript module, Tauri shell, loopback server, and React UI
  implemented. Round 1: all core tests pass, UI type-checks and builds, browser mock reviewed
  with Playwright screenshots, and Tauri dev build compiled and ran.
- 2026-12-25: Initial Linux verification: generated-source preview and recording, display preview
  through xcap (screen only and screen with camera PiP), camera preview, local transcription transcript
  and captioned MP4, and library delete. Fixed camera format selection when MJPEG is absent.
  Encoder logs are removed during finalize and kept on encoder failure for recovery. Added the
  real-speech transcription integration test (JFK fixture).
- Camera follow-up: Linux camera capture was consolidated onto FFmpeg/V4L2 only and nokhwa was
  removed from the Linux dependency graph (ADR 0004). Enumeration scans `/dev/video*` with
  sysfs names and an ffprobe capture check; opening tries MJPEG, YUYV, any 1280x720, then the
  device default, and reads RGBA frames from FFmpeg stdout. Verified with virtual YUYV and YU12
  camera feeds and a real Tauri preview. Windows/macOS keep the nokhwa backend until FFmpeg
  DirectShow/AVFoundation enumeration can be tested.
- Real-time pacing fix: a user take played at roughly 2x. The 1080p Balanced pipeline was
  CPU-bound (shadow/border/blend work every frame, scalar NV12 conversion, slow x264 preset) and
  the engine skipped late ticks, shrinking the encoded duration relative to wall time. Fixes:
  cached shadow bases, row-copy rounded blits, outline-only strokes, four-way NV12 conversion,
  faster 1080p x264 presets with zerolatency, and duplicate-frame slot filling so every wall-clock
  tick reaches the encoder. Added `tests/pacing.rs`; 3 s of 1080p wall time now produces a ~3.0 s
  container.
- Added Open folder (library deck, grid, preview; `reveal_recording`) and a performance pass:
  async preview worker, fresh/repeated frame metrics, and a manual real-source pacing probe.
  UI health warning and longer soak tests remain.
- 0.1.1 performance pass: switched recording to 24 fps end to end, added hardware H.264
  auto-probing with libx264 fallback, captured camera frames directly at PiP size, capped the
  compositor pool at two threads, optimized NV12 conversion, vendored xcap with a 24 fps source
  cap, and made the recording UI static with only a 1 Hz timer. Heavy pacing and transcription
  checks are manual ignored probes so the default test suite stays lightweight.
- 0.1.2 transcription and build pass: setup scripts download the quantized `ggml-base-q5_1.bin`
  model with a pinned checksum; model discovery prefers quantized files; whisper uses greedy
  decoding and a 4-thread cap; the recorder toolbar has a persisted spoken-language selector that
  skips auto-detection when set; Tauri queues transcription jobs to one FIFO worker thread.
  Cargo profiles use line-table debug info, targeted dependency optimization, an unoptimized test
  profile, and release thin LTO with 16 codegen units for faster builds.
- 0.1.7 one-click install: added GitHub Releases workflow publishing stable Linux AppImage/tools/SHA256SUMS plus Windows and macOS bundles. `install.sh` downloads the AppImage and a self-contained FFmpeg + local transcription + quantized model tool bundle, verifies checksums, extracts the AppImage into `~/.local/share/sonder-tide`, installs tools into app data, and creates the desktop launcher. Tool discovery now prefers bundled FFmpeg/ffprobe in app data.
- 0.1.9 Windows one-click dependencies: the NSIS installer runs a post-install hook that downloads `SonderTide-windows-tools-x86_64.zip` and its checksum from GitHub Releases into `%APPDATA%\com.sondertide.app`, installing FFmpeg, ffprobe, local transcription, and the model automatically. Windows release workflow packages and uploads the tool bundle. macOS dmg remains disabled.
- Remaining before v1 can ship: real microphone capture verification, real-device recording on
  each OS and permission flows, detection milestone, encoder collapse watchdog, close-window
  confirmation, packaging/signing, CI, and shareable copies of installers.
