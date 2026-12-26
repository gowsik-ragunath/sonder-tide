# Sonder Tide

A local-first desktop recorder for screen, camera, and microphone. Sonder Tide composes one
polished 16:9 video while you record, keeps every take in a private library, and writes final
captions with whisper.cpp after you stop. No account, no cloud, no uploads.

![Recorder](docs/screenshots/recorder-idle.png)

## What works in this build

- Native capture engine in Rust: display (`xcap`), camera (FFmpeg over V4L2 on Linux for every
  camera; `nokhwa` on Windows and macOS until the FFmpeg DirectShow and AVFoundation paths are
  verified), microphone (`cpal`), plus a deterministic generated test scene that needs no
  permissions.
- Live composition: screen card, rounded camera picture-in-picture in any corner, camera-only,
  screen-only, a forest-green to burnt-orange tide backdrop with peach and cream accents, and
  optional CPU-drawn detection overlay primitives.
- Live encoding through FFmpeg while recording. Video and audio arrive over two loopback TCP
  inputs; output is a fragmented MP4, then a stream-copy remux to a faststart `video.mp4`.
- Live JPEG preview streamed to the app over a token-protected local WebSocket.
- Local SQLite library with deck and grid views, rename, delete, **Open folder**, posters, and
  crash recovery for interrupted recordings.
- Preview page with a custom Range-backed player, scrubber, clickable transcript rail, caption
  overlay, on/off captions, and **Open folder** to reveal the actual files on disk.
- Final-only transcription with whisper.cpp (one pass over the finished audio), quantized base
  model, greedy decoding, optional language selector, serialized jobs, WebVTT sidecar,
  soft-muxed captioned MP4, and retryable failures.
- A browser-only mock bridge (`bun run dev`) with generated scenes and sample recordings so the
  UI can be reviewed without Tauri.

Visual identity: the entire app uses the Color Hunt palette
[#09251C / #A55704 / #F3D2AF / #F8EADC](https://colorhunt.co/palette/09251ca55704f3d2aff8eadc).
The deep green is the canvas, burnt orange carries energy and the primary action highlight,
peach and cream handle text, cards, accents, and controls. The same four colors drive generated
scenes, the native compositor backdrop, mock posters, and the app icon. Tokens live in
`src/styles/index.css`.

Verified end-to-end on Linux (KDE Wayland) during the first build session:

- The Tauri app ran with the native engine, served live preview over the local WebSocket, and
  displayed it on the WebKitGTK canvas.
- A real display preview (screen only and screen + camera picture-in-picture) captured the
  desktop through `xcap`. Recorded demo output was not used for this check.
- Real camera previews worked in the Tauri app with FFmpeg as the only Linux camera backend:
  first a YUYV30 test pattern, then a YU12 1920x1080 virtual camera. Linux now accepts every
  pixel format FFmpeg/V4L2 can decode and has no `nokhwa` dependency.
- An 8-second 1080p demo take was recorded, remuxed, played back through the Range server, and
  transcribed by whisper.cpp into a VTT sidecar and captioned MP4. The take was then deleted
  through the real library UI.
- Real spoken-word transcription is covered by an automated integration test using the
  public-domain JFK sample from whisper.cpp.

Not implemented or not yet verified: ONNX face/object detection worker and its UI (detection
boxes can already be drawn by the compositor), verified microphone capture, verified real-device
recording on Windows and macOS, signed installers, CI, and a clean close-window confirmation
during recording. Hardware H.264 encoders are auto-probed with libx264 fallback (VAAPI verified
on Linux; NVENC, QSV, AMF, VideoToolbox, and Media Foundation paths are ready but unverified). See
[docs/plans/v1-build-plan.md](docs/plans/v1-build-plan.md) and
[docs/platform-support.md](docs/platform-support.md) for details.

## Stack

- Tauri 2 (`src-tauri`), Rust 2021, Tokio, Axum, SQLite via `rusqlite`
- React 19, TypeScript, Vite 8, Tailwind CSS v4, Motion, Lucide
- `sonder-core` workspace crate: capture adapters, compositor, FFmpeg orchestration, library,
  whisper integration. No Tauri dependency, so the whole engine is testable with `cargo test`.
- External tools: FFmpeg (required), whisper.cpp CLI plus a GGML model (optional, for captions)

## Quick start

Prerequisites: Bun, Rust (stable, 1.85 or newer), FFmpeg and `ffprobe` on `PATH`, and the Tauri 2
system dependencies for your OS. On Linux that means WebKitGTK 4.1, GTK 3, libsoup 3, ALSA, and
PipeWire client libraries (for the Wayland portal path).

```bash
bun install
bash scripts/setup-whisper.sh        # optional: pinned whisper.cpp + quantized multilingual base model
bun run app:dev                      # launches the Tauri desktop app
```

On Windows PowerShell use `powershell -ExecutionPolicy Bypass -File scripts/setup-whisper.ps1`.
The script downloads into `.tools/` inside the project (git-ignored) and verifies SHA-256
checksums. On macOS, build whisper.cpp with CMake and place `whisper-cli` plus its dylibs in
`.tools/whisper/bin/`, or set `SONDER_WHISPER_BIN` and `SONDER_WHISPER_MODEL`.

### Camera says no usable camera?

Sonder Tide only lists cameras that can actually deliver frames. On Linux, every camera runs
through FFmpeg's V4L2 input, so formats such as YUYV, MJPEG, NV12, and YU12/I420 are all
supported. Idle output-only `v4l2loopback` nodes are ignored instead of being offered and then
failing when switched on. Things to check:

1. Confirm the OS sees a camera. On Linux: `v4l2-ctl --list-devices` and
   `wpctl status` should show a real capture device. A VM or remote desktop session only sees a
   camera if it is passed through to the guest/session.
2. Close other apps that may be using the camera, then open the Camera toolbar item again or
   press **Rescan cameras**. The list refreshes each time the popover opens.
3. For layout testing without hardware, turn on **Test** and Camera; the generated test scene
   includes a camera bubble.

If a real camera is listed by the OS but Sonder Tide rejects it, start the app from a terminal
and share the full "Camera capture failed: ..." note. It now includes the device index and the
format probe details.

Browser-only UI preview (no native recording, uses the mock bridge):

```bash
bun run dev                          # http://localhost:1420
```

## Verification

```bash
cargo test -p sonder-core            # 25 unit tests + demo, recovery, pacing, real-speech tests
bun run test                         # Vitest (format helpers)
bun run check                        # TypeScript strict check
bun run build                        # production frontend build
cargo check -p sonder-tide           # Tauri shell compile check
```

The synthetic end-to-end test starts the real engine, captures the generated demo scene, records
about 1.6 seconds through FFmpeg, remuxes it, extracts a poster, and verifies the library row.
The FFmpeg integration test encodes, remuxes, probes, and extracts a poster as well. The
transcription test swaps speech audio into a real take and runs the full whisper.cpp, VTT, and
caption-mux path when `.tools/` is installed; it prints a skip message otherwise.

Screens from this build are in [docs/screenshots/](docs/screenshots/). Browser mock screens are
labelled; `recorder-tauri-recording.png`, `tauri-preview.png`, and `preview-tauri-native.png` were
captured from the real Tauri app running the native engine on Linux.

To try the app without hardware permissions, click **Test** in the toolbar, then the record orb.
To try real devices, leave Test off, choose Screen, Camera, and/or Mic, then click
**Preview sources** or the record orb. On Wayland the system screen picker appears when capture
starts.

## Project map

```text
src/                        React UI (feature folders)
  features/recorder/        capture setup, preview canvas, design-heavy recorder page
  features/preview/         custom player, transcript rail, preview page
  features/library/         deck and grid library with rename/delete
  components/ui/            shared primitives (Modal, Switch, StatusBadge, Logo)
  lib/                      bridge, contracts, formatting, media URL hook

crates/sonder-core/src/
  capture/                  screen, camera, microphone adapters and synthetic sources
  compose/                  CPU compositor, rounded cards, NV12 conversion, JPEG preview
  encode/                   FFmpeg sidecar, fragmented MP4, remux, poster, subtitle mux
  engine/                   preview/record session orchestration
  library/                  SQLite schema and repository
  transcript/               whisper.cpp runner, JSON parser, WebVTT writer
  media/                    external tool discovery
  service.rs                high-level recorder operations + recovery

src-tauri/src/              thin Tauri shell: commands, local server, AppState
docs/                       plan, architecture, ADRs, testing, platform notes
scripts/                    pinned whisper.cpp setup scripts
```

## Documentation

- [Plan and build log](docs/plans/v1-build-plan.md)
- [Architecture](docs/architecture.md)
- [Capture and encoding pipeline](docs/capture-pipeline.md)
- [Data model, commands, and events](docs/data-model.md)
- [Platform support and permissions](docs/platform-support.md)
- [Testing](docs/testing.md)
- [Agent guide](AGENTS.md)

## Notes on tools and licenses

FFmpeg is executed as a separately installed tool, never linked into the app. Sonder Tide invokes
it only from Rust. Before distributing installers, review FFmpeg build/codec obligations for your
chosen encoder (the default `libx264` path is GPL; hardware encoders and LGPL FFmpeg builds have
different terms). whisper.cpp is MIT; the multilingual base model is downloaded from the
whisper.cpp model collection under its own terms. `xcap`, `nokhwa`, `cpal`, Tauri, and the Rust
crates used here have their own licenses.

## Builds and packaging

`bun run app:build` uses the Tauri bundler. Desktop-specific config lives in
`src-tauri/tauri.conf.json`:

- Linux: Debian package (`.deb`), RPM (`.rpm`), and AppImage. The desktop entry and icons use the
  GTK application id `com.sondertide.app`, so Wayland taskbars match the window to the Sonder
  Tide icon. For local development, run `bash scripts/install-dev-desktop.sh` once after the first
  debug build so the taskbar shows the app icon instead of a generic placeholder.
- Windows: NSIS setup executable (`.exe`). Build on Windows or a Windows CI runner.
- macOS: `.app` and `.dmg`. Build on macOS or a macOS CI runner; Signing and notarization require
  an Apple Developer certificate.

Windows and macOS bundles cannot be cross-compiled from Linux. The bundled
`.github/workflows/build.yml` workflow builds Linux bundles, the Windows `.exe`, and the macOS
`.dmg` on native runners and uploads them as artifacts. It runs on manual dispatch or version tags.
Packaged builds do not include FFmpeg or the whisper.cpp model; install FFmpeg on the system and
run the whisper setup script or set `SONDER_FFMPEG`, `SONDER_WHISPER_BIN`, and
`SONDER_WHISPER_MODEL`.

