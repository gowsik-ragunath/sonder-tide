# Recorder Feature

The recorder page is the home screen at `/`. It owns source selection, capture preview, record and
stop actions, and the live recording chrome.

## Public surface

- `RecorderPage` (default route element). Everything else in this folder is private to the
  feature.
- `useRecorderController` is the state machine; UI components receive it as a prop. It never
  imports library or preview internals.

## Files

| File | Responsibility |
|---|---|
| `RecorderPage.tsx` | Layout, stage card and ghost stack, live REC/PREVIEW chips, action row, keyboard Escape to stop a preview. During recording it adds `recording-mode` and hides the toolbar, ghost cards, preview canvas, and side actions, leaving only the static stage, timer, and stop orb. |
| `useRecorderController.ts` | Device loading, UI phase machine, engine status subscription, preview/record/stop flows, background save on unmount |
| `PreviewCanvas.tsx` | Draws binary WebSocket JPEG preview frames to a 16:9 canvas; delegates mock:// URLs to the browser scene |
| `mockPreview.ts` | Canvas 2D mock scene used only by the browser mock bridge |
| `IdleStageArt.tsx` | Standby composition and loading overlay, plus `RecordingStageArt` ("Recording in progress" stage with elapsed timer) shown while recording |
| `RecorderToolbar.tsx` | Floating pill toolbar and popovers for Screen, Camera, Mic, Layout, Quality, Language, and the Test toggle |
| `README.md` | This file |

## UI state machine

```text
idle -> preparing -> preview -> arming -> recording -> stopping -> (navigate to /recordings/:id)
  ^         |           |         |
  |         v           v         v
  +------ error <-------+---------+
```

- `preparing`: `prepare_preview` is in flight (devices opening, portal prompt may appear).
- `preview`: a capture session exists. Frames may still be pending; `hasPreviewFrame` controls
  when the standby art is replaced by the canvas.
- `arming`: the record button has been pressed against an existing or new preview. The controller
  waits until every enabled video source reports a first frame, then calls `begin_recording`.
- `recording`: engine has acknowledged Begin (status event also drives this). Timer uses
  `EngineStatus.elapsedMs`.
- `stopping`: stop has been requested; the backend is finishing FFmpeg and remuxing.
- `error`: no session or the last action failed. Editing config or pressing record starts fresh.
- Any config edit while idle/preview/error cancels an active preview and returns to `idle`.
  Config edits are ignored during `preparing`, `arming`, `recording`, and `stopping`.

## Invariants and gotchas

- The record button is enabled without a preview: it prepares, waits for ready sources, and
  begins automatically. The separate Preview button only starts or stops a preview.
- `begin_recording` is refused by the engine until configured video sources have frames. The
  frontend wait loop polls `statusRef`, which is updated synchronously by the status listener, so
  it does not depend on React render timing.
- Do not rely on the WebView canvas or timers for recording. The canvas is preview only.
- The controller's unmount cleanup cancels preview-only sessions and calls `stop_recording` in the
  background if a recording was active, so changing routes does not strand the engine. A proper
  in-app confirm dialog for leaving or closing during recording is still pending.
- `detection` is present in config for forward compatibility and is intentionally not shown in
  the toolbar yet. `transcriptionLanguage` defaults to `auto`, persists in localStorage, and is
  passed to `stop_recording` and `retry_transcription`.
- `PreviewCanvas` keeps the WebSocket open while covered by `IdleStageArt` during preview, but is
  intentionally unmounted once `phase` is `recording` or `stopping`. The stage then shows the
  static `RecordingStageArt` (timer and "Recording in progress" only) and the engine skips
  preview stage copies during recording, keeping the preview path off the recording CPU budget.
- While recording, `recording-mode` disables animations, transitions, and backdrop blur in CSS,
  and the engine emits status once per second instead of every 180 ms. Keep new recording UI
  static or make it opt out of `recording-mode` only with a measured reason; continuous animation
  also creates desktop damage that forces screen capture to keep decoding frames.
- The Screen popover offers Whole screen and Single window. On Wayland, Single window uses the
  desktop portal picker to choose one window; other platforms currently keep display capture.
- Output and capture run at 24 fps (`EngineManager` `FPS`, encoder settings, camera FFmpeg,
  synthetic demo, mock bridge).
- Escape stops a preview, never an active recording.

## Dependencies

- `bridge` (`src/lib/bridge.ts`) for all backend calls.
- `contracts.ts` for `RecordingConfig`, `DeviceLists`, `EngineStatus`, and `PreviewInfo`.
- Shared primitives: `Switch`, `Modal` (not used here yet), `IconButton` patterns in CSS.

## Tests and manual checks

No component tests yet. Automated coverage for the flows lives in `cargo test -p sonder-core`
(`tests/demo_recording.rs`) and manual UI checks are listed in `docs/testing.md`.
