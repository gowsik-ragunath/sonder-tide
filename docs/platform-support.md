# Platform Support and Permissions

Last updated: 2026-12-25, during the first build session.

Sonder Tide is designed for all three desktop platforms, but "implemented" and "verified" are not
the same thing. This page is the honest capability matrix. Update it whenever real hardware is
tested.

## Matrix

| Area | Linux | Windows | macOS |
|---|---|---|---|
| Tauri shell build | Dev build compiles and ran on KDE Wayland | Not built in this session | Not built in this session |
| Display capture | Verified in the Tauri app on KDE Wayland: real full-desktop preview (screen only and screen + camera PiP) through `xcap`; recording of real desktop content not performed | `xcap` 0.11 Windows Graphics Capture/DXGI path compiled but unverified | `xcap` 0.11 ScreenCaptureKit path compiled but unverified |
| Camera | FFmpeg over V4L2 for every camera. Verified in the Tauri app with a YUYV test pattern and a 1920x1080 YU12 virtual camera; no nokhwa dependency on Linux | `nokhwa` Media Foundation backend; unverified | `nokhwa` AVFoundation backend; unverified |
| Microphone | Enumerated by `cpal`; real microphone capture not yet verified (demo takes used generated audio) | `cpal` WASAPI backend; unverified | `cpal` CoreAudio backend; unverified |
| Generated test sources | Verified end-to-end in Tauri: preview, 1080p recording, remux, poster, playback, transcription | Same code path; not run on Windows yet | Same code path; not run on macOS yet |
| FFmpeg encode/remux | Verified by Rust integration tests with system FFmpeg n9.1 (libx264/AAC) and by a real Tauri recording | Requires `ffmpeg.exe` on PATH or `SONDER_FFMPEG`; unverified | Requires `ffmpeg` on PATH or `SONDER_FFMPEG`; unverified |
| whisper.cpp CLI | Prebuilt b5907 Linux x86_64 installed by script and verified in the Tauri app and in the JFK speech integration test | Setup script downloads a prebuilt Windows x64 archive; unverified | Script does not bundle a prebuilt; build from source with CMake; unverified |
| Bundle | `deb` dependency on `ffmpeg` declared; AppImage/rpm and release bundles untested | Installer creation and signing pending | Signing, hardened runtime, notarization pending |

## Linux

- Reference development environment: KDE Wayland session with PipeWire, PulseAudio compatibility,
  a V4L2 camera at `/dev/video0`, WebKitGTK 4.1, GTK 3, and FFmpeg 9.1.
- Display capture is delegated to `xcap`. On the KDE Wayland development machine, a real
  full-desktop preview was verified with no custom prompt handling in Sonder Tide; xcap handled
  the KWin path itself. GNOME/Mutter and xdg-desktop-portal paths remain unverified here. The
  fallback `list_screens()` always offers an "Entire display" entry when enumeration is empty.
- Linux camera capture is FFmpeg over V4L2 only, with no nokhwa code or dependency on Linux
  (ADR 0004). The adapter scans `/dev/video*`, reads labels from sysfs, and uses ffprobe with a
  2.5 s timeout to hide nodes that cannot provide a capture stream. Opening tries input
  preferences in order: MJPEG 1280x720 at 30 fps, YUYV 1280x720 at 30 fps, any format at
  1280x720, then the device's current format. FFmpeg outputs RGBA at 30 fps, capped at 1280x720
  and aspect-preserving.
- This handles planar YU12/I420 and other formats nokhwa never decoded. Both a YUYV30 test
  pattern and a live 1920x1080 YU12 virtual camera were verified in the Tauri app. In the
  development environment there is no physical USB webcam; `lsusb` shows none and the desktop
  portal reports `IsCameraPresent = false`. An idle output-only `v4l2loopback` node is hidden and
  the Camera popover shows "No usable camera is detected" with a Rescan button. Starting a virtual
  camera producer later and pressing Rescan (or reopening the popover, which rescans) makes it
  selectable.
- Windows and macOS still use nokhwa. Moving them to FFmpeg requires parsing DirectShow
  (`-list_devices true -f dshow -i dummy`) and AVFoundation (`-list_devices true -f avfoundation
  -i ""`) device lists, handling names with special characters, and verifying camera permission
  behavior for a spawned FFmpeg process. That work needs real Windows and macOS machines.
- X11 sessions use xcap's X11 capture path. XWayland-only capture is not treated as equivalent to
  a full Wayland desktop capture.
- The microphone is expected to appear through ALSA's PulseAudio/PipeWire plugin. Selecting a
  specific non-default device by index depends on `cpal`'s enumeration order, which can include
  ALSA "default", "pipewire", and hardware entries.
- Packaging: prefer `deb`/`rpm` over sandboxed formats for v1. Flatpak/Snap portal permissions are
  not tested and are out of scope for the first release.

## Windows

- Runtime prerequisite: WebView2 Runtime (installed by Windows 10/11 by default, bootstrapper
  still needed for older images).
- Display capture uses xcap's Windows Graphics Capture or DXGI backend. Windows 10 1903 or newer
  is the practical minimum for WGC. HDR displays are not handled specially; SDR frames only.
- Camera and microphone are subject to Windows privacy settings (Settings > Privacy & security >
  Camera / Microphone). A denied permission surfaces as a capture error in the stage note; the
  user can enable access and try again.
- The FFmpeg sidecar (`ffmpeg.exe`) must be installed or bundled and its path supplied through
  `SONDER_FFMPEG` until packaging work adds it as a bundled resource.
- `scripts/setup-whisper.ps1` downloads `whisper-bin-x64.zip` (build b5907) plus the base model
  into `.tools\`. This path has not been executed on a Windows machine in this build session.
- Pending: `infoPlist` equivalent is not needed, but installer metadata, code signing, and
  SmartScreen behavior need a real Windows build. `CREATE_NO_WINDOW` is applied to the FFmpeg
  spawn so no console window should appear.

## macOS

- Screen capture uses ScreenCaptureKit through xcap. macOS requires Screen Recording permission
  for the app; after granting it, the app generally must be relaunched. A real signed app bundle
  is required for a stable TCC identity; running an unsigned dev binary can produce repeated or
  confusing permission prompts.
- Camera and microphone need usage descriptions in `Info.plist` and the corresponding hardened
  runtime entitlements when signing. These keys are NOT yet configured in `tauri.conf.json`; add
  them before attempting a macOS build:
  - `NSCameraUsageDescription`
  - `NSMicrophoneUsageDescription`
  - hardened runtime: `com.apple.security.device.camera`, `com.apple.security.device.audio-input`
  - screen recording does not use an entitlement; it is a TCC user grant.
- No prebuilt whisper.cpp CLI is bundled by the setup script for macOS. Build from source with
  CMake (release b5907 or newer), or install `whisper-cli` plus dylibs in `.tools/whisper/bin/`
  and set `SONDER_WHISPER_BIN` / `SONDER_WHISPER_MODEL` as needed.
- Apple Silicon and Intel are both intended targets; neither has been verified here.

## Permissions and failure behavior in the app

There is no custom permission center yet. Permission prompts are triggered by the underlying
capture APIs when a source is opened. Failure messages set by the adapters include:

- `"Screen capture failed: ..."` when xcap cannot create or run a recorder.
- `"Camera capture failed: ..."` when the camera cannot be opened or stops delivering frames.
- `"Microphone capture failed: ..."` or `"Microphone stream error: ..."` for device and stream
  failures.

The engine refuses to start recording while a current capture error exists, and shows the error
as a note above the recorder toolbar. During recording, a source failure keeps the take alive
with held frames or silence and surfaces the same message. Built-in "open system settings" deep
links are a future polish item.

## Version targets

- Rust: stable 1.85+ (the workspace uses edition 2021; `Option::is_none_or` requires 1.82).
- Tauri: 2.13.x (CLI 2.13.x, `tauri-build` 2.8.x).
- FFmpeg: tested with n9.1; flags used are long-standing and should work on FFmpeg 6+.
- whisper.cpp: prebuilt b5907 (reports version 1.9.6). JSON output format is parsed defensively
  with offsets and timestamp fallback.
- Node/Bun: Vite 8 requires Node 20.19+ or 22.12+; Bun 1.x is used for scripts and lockfile.
- Linux system libraries: WebKitGTK 4.1, GTK 3, libsoup 3, ALSA, PipeWire client libraries,
  xcb/X11 and Wayland client libraries (xcap pulls its own Rust-side deps where possible).
