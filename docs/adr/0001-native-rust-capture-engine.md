# ADR 0001: Native Rust capture and composition engine

- Date: 2026-12-25
- Status: accepted, implemented foundation

## Context

The original idea used browser `MediaRecorder`, `getDisplayMedia`, and a WebView canvas. That is
simple and works well in Chromium. Sonder Tide v1 must record reliably on Windows, macOS, and
Linux. Tauri uses three different webviews (WebView2, WKWebView, WebKitGTK), and they do not offer
equivalent screen capture, permission, or background rendering behavior. A recording that freezes
when the window is minimized is not acceptable.

## Decision

Capture, composition, and encoding run in Rust. The WebView hosts only the interface and paints
JPEG preview frames to a canvas. `sonder-core` owns all media work and has no Tauri dependency.
Tauri owns the window, command boundary, and loopback server.

For the first implementation, capture uses maintained cross-platform crates behind
`sonder-core::capture`:

- `xcap` 0.11 for displays (`Monitor::video_recorder`), covering Wayland, X11, Windows Graphics
  Capture/DXGI, and ScreenCaptureKit.
- `nokhwa` for cameras (V4L2, Media Foundation, AVFoundation).
- `cpal` 0.15.3 for microphones (ALSA/PipeWire, WASAPI, CoreAudio).

## Alternatives considered

- **WebView MediaRecorder + canvas**: rejected because consistency across the three required OS
  webviews cannot be guaranteed. It remains useful only as the browser mock, not real capture.
- **`scap` 0.1.0-beta.1**: evaluated first. Its Linux backend pulls `pipewire` 0.8 / `libspa` 0.8,
  whose bindings failed to compile against the system SPA headers on Rust 1.98 (`spa_pod_builder`
  fields were generated as opaque). It is also beta and did not cover camera/microphone capture.
  Replacing it with xcap 0.11 (pipewire 0.10 era, active video recorder, cross-platform) removed
  the build failure and covered all three screen backends.
- **Hand-written OS adapters for every source**: deferred. The capture modules already isolate
  each source and the engine only sees frame/audio slots. If xcap or nokhwa proves unreliable on
  a platform, replace that adapter without touching the engine, compositor, or encoder.

## Consequences

- The UI is no longer capable of capturing media by itself; Tauri is required for real recording.
- Tauri commands stay responsive because capture setup runs on worker threads. The native engine
  also makes the synthetic test path trivial.
- Cross-platform crates reduce OS-specific code, but real-hardware verification on each OS is
  still mandatory. See `docs/platform-support.md`.
- The engine can later move from the CPU compositor to wgpu, or from cross-platform crates to
  platform-native adapters, behind the same boundaries.
