# Testing

## Automated suites

| Command | What it covers |
|---|---|
| `cargo test -p sonder-core` | 25 unit tests (including one ignored live-camera probe), the synthetic end-to-end recording test, recovery test, real-time pacing test, and (when `.tools/` exists) the real-speech transcription integration test |
| `cargo check -p sonder-tide` | Tauri shell compiles with the current core and server code |
| `bun run check` | Strict TypeScript check of the React UI |
| `bun run build` | TypeScript + Vite production bundle |
| `bun run test` | Vitest: format helpers (`src/lib/format.test.ts`) |

The current Rust tests cover:

- config validation and JSON contract naming
- BGRA to RGBA conversion, frame slots, audio ring padding and overflow
- synthetic frame generation and change over time
- NV12 black/white/red values, rounded compositing, camera PiP placement, overlay boxes,
  preview JPEG headers
- audio sample allocation for 48 kHz and 44.1 kHz over 30 frames
- FFmpeg argument construction, live encode through loopback TCP, remux, `ffprobe` verification
  of codec/size/duration, and poster JPEG extraction (skipped when `ffmpeg`/`ffprobe` are absent)
- SQLite create/list/rename/delete, microphone-skipped transcript state, unfinished row query,
  and path-traversal-safe deletion
- whisper JSON parsing, timestamp fallback, WebVTT formatting
- HTTP Range parser cases (unit tests in `src-tauri/src/server.rs`)
- synthetic recording lifecycle: preview frame arrives, begin, record ~1.6 s, stop, remux,
  poster, row ready, cleanup, and `EngineStatus` phases
- `tests/recovery.rs`: a take interrupted before the service could finalize it leaves a part file
  and a `recording` row; a fresh `Recorder::recover_interrupted` remuxes it to a ready take with
  poster, removes the part, and marks transcription skipped for a silent recording.
- `tests/pacing.rs`: records the default 1080p screen + camera Balanced configuration for three
  seconds and checks that the encoded container duration matches wall time (0.85x to 1.06x), so a
  slow machine repeats frames instead of producing a fast-forward video. It also prints the
  fresh/repeated frame counts from `EngineStatus`.
- `tests/real_pacing.rs` (ignored; manual): opens the real display, camera, and microphone,
  records 8 seconds to a temporary folder, and prints fresh/repeated frames plus per-stage
  timings from `SONDER_DEBUG_STATS=1`. Run with
  `SONDER_DEBUG_STATS=1 cargo test -p sonder-core --test real_pacing -- --ignored --nocapture`.
- `tests/transcription.rs`: takes a real demo recording, swaps in the public-domain JFK speech
  fixture, runs the full whisper.cpp transcription, checks the transcript contains "ask not" and
  "country", verifies VTT, soft-muxed caption stream via `ffprobe`, and idempotent retry. Skips
  with a printed message if whisper.cpp or a model is not installed.

### First-session verification record (Linux, KDE Wayland)

What was actually run on 2026-12-25:

- `cargo test -p sonder-core`: 25 unit tests (1 ignored), demo recording test, recovery test, and
  transcription test passed with the pinned whisper.cpp b5907 and `ggml-base.bin` installed in
  `.tools/`.
- `bun run test`: 5 tests passed. `bun run check` and `bun run build` passed.
- `bun run app:dev` compiled and opened the Tauri window. Using AT-SPI to drive the real WebKit
  UI: generated test preview streamed over the WebSocket, a ~8 second 1080p take recorded, stop
  opened the preview with real local video playback, whisper produced a transcript for the
  generated tones (`(upbeat music)`), and `video.captioned.mp4` existed. Rename was exercised in
  the browser mock; delete was exercised in the real library UI and removed the files and row.
- Real display preview worked in the Tauri app (screen-only and screen + camera PiP) on KDE
  Wayland. No real desktop recording was made during verification.
- Real camera preview worked in the Tauri app once an ffmpeg test pattern was fed to the
  `v4l2loopback` device at 640x480 YUYV30. The first attempt failed with the MJPEG-only request
  and led to the current format fallback list.
- With no producer running, Linux camera enumeration now hides the output-only dummy node and
  the Camera popover shows "No usable camera is detected" with a Rescan button. Starting the
  v4l2loopback producer and pressing Rescan made "Dummy video device (0x0000)" selectable. This
  was verified in the real Tauri app through AT-SPI.
- Camera follow-up from the same session: a 1920x1080 planar YU12 virtual camera became active
  on `/dev/video0`. Nokhwa never supported YU12, so Linux camera capture was consolidated onto
  FFmpeg/V4L2 only and nokhwa was removed from the Linux build (ADR 0004). Enumeration scans
  `/dev/video*`, reads sysfs names, and keeps only nodes ffprobe can open as capture. Verified
  with `cargo test -p sonder-core real_camera_delivers_rgba_frames -- --ignored` (reports a
  1280x720 RGBA frame) and by starting a live camera preview in the running Tauri app with no
  error state.
- Performance and smoothness follow-up: added engine metrics (`freshFrames`, `repeatedFrames`,
  per-stage timings behind `SONDER_DEBUG_STATS=1`), moved preview JPEG work to a worker thread,
  enabled rayon for screen resizing and NV12 conversion, and added the ignored real-source
  pacing probe. After the changes, the real screen + camera + microphone probe recorded 8 seconds
  as 241 frames, all 241 fresh with 0 repeated, average composite 25.3 ms, NV12 5.9 ms, encoder
  send 1.0 ms, and a 8.05 s container. Earlier under concurrent app load the same probe saw 53.6%
  repeated frames with 53.4 ms composites. Remaining caveat: heavy CPU contention can still raise
  the repeat count; output stays 1x but motion can briefly freeze, and the UI does not yet surface
  a health warning.
- Added **Open folder** to the library deck, grid cards, and preview action pill. Backed by a
  `reveal_recording` Tauri command and `Recorder::reveal_recording` (xdg-open on Linux, Finder
  selection on macOS, Explorer selection on Windows). Browser mock explains that folder reveal
  requires the desktop app.
- 2x playback fix: `tests/pacing.rs` records 1080p screen + camera at Balanced for three seconds
  and requires both the service and `ffprobe` container durations to track wall time. After the
  fix, a real Tauri demo take with 6.13 seconds of record-button wall time produced a 6.03 s
  library duration and a 6.05 s container (181 frames at 30 fps). Before the fix a 3.6 s wall
  interval produced an 833 ms file. The test take was deleted through the real UI.
- The development machine has no physical USB webcam; the verified camera feeds were virtual
  cameras. A real physical camera or VM pass-through is still a separate verification step. The
  app handles idle output-only v4l2loopback nodes as "no usable camera" rather than an error.
- Microphone input was enumerated, but no physical microphone capture or spoken-word Tauri take
  has been verified yet. Spoken-word transcription is covered by the JFK integration test.

### Whisper integration check without a Tauri recording

The synthetic microphone is a musical tone, which whisper correctly treats as non-speech. To
verify the CLI and JSON parser against real speech:

```bash
bash scripts/setup-whisper.sh
curl -fsSL -o /tmp/jfk.wav https://github.com/ggml-org/whisper.cpp/raw/master/samples/jfk.wav
.tools/whisper/bin/whisper-cli -m .tools/models/ggml-base.bin -f /tmp/jfk.wav \
  -l auto -t 4 -oj -of /tmp/jfk-out -np
python3 - <<'PY'
import json
d = json.load(open('/tmp/jfk-out.json'))
print(d['result']['language'], [s['text'] for s in d['transcription']])
PY
```

Expected: English, two segments containing the "ask not what your country can do for you" line.
This exercises the same binary, model, and JSON shape the app uses. A real recording with speech
should then produce `transcript.json`, `captions.vtt`, and `video.captioned.mp4` after stop.

## Manual test checklist

Run these in the Tauri app with `bun run app:dev`. The browser mock is useful for UI checks but
does not exercise capture, FFmpeg, SQLite, or whisper.

### A. Synthetic end-to-end (no permissions)

These steps were executed in the real Tauri app with AT-SPI driving the UI and are partly
automated through `cargo test -p sonder-core` (demo and transcription tests). Keep the manual
walkthrough for UI regressions.

1. Open the app. Confirm source defaults populate and the standby stage renders.
2. Click **Test**. Toolbar dots should show Screen, Mic, and Test active if devices were found.
3. Click the record orb. Wait 5 to 10 seconds, then stop.
4. Preview page should open with a poster/video, play, scrub, and show caption overlay after
   transcription. If whisper is not installed, the transcript panel should show a retryable error.
5. Library shows the new take with title, duration, resolution, Voice, and status.
6. Rename it, confirm the deck and preview header update. Delete a throwaway take and confirm.

### B. Real capture on each OS

For each platform, record a 30 to 60 second take with every combination:

- [x] Screen only, no mic. Linux preview was verified; a real screen recording without a mic was
      not made. Synthetic no-mic state is covered by library tests.
- [x] Camera only, with mic. Linux camera preview was verified with the v4l2loopback test pattern.
      A camera-only recording with a real microphone is still pending.
- [x] Screen + camera + mic. Linux real preview with PiP and a synthetic 1080p camera+screen preview
      were verified. The fully real recording combination is still pending.
- [ ] Screen with non-16:9 aspect, camera only at 4:3. Verify contained vs cover behavior.
- [ ] Each PiP corner setting.
- [ ] 720p and 1080p, each quality preset.
- [ ] Cancel the macOS/Linux screen prompt. A clear note should appear; no recording should start.
- [ ] Deny camera or microphone permission, then grant it and retry.
- [ ] Unplug the microphone during recording. The take should finish with silence for the rest.
- [ ] Move/resize windows, minimize the app, and switch workspaces while recording. Output must
      stay continuous.
- [ ] Play the output in the app and in VLC/mpv. Check audio sync at the start, middle, and end.
- [ ] Kill the app mid-recording (`kill -9`). Relaunch and confirm the library recovers a playable
      video from `recording.part.mp4`. The automated recovery test covers a dropped engine that
      leaves a finalized fragmented part file; a real forced process kill is still worth running.

### C. Transcription

1. Install whisper with `scripts/setup-whisper.sh`, or set `SONDER_WHISPER_BIN` and
   `SONDER_WHISPER_MODEL`, then relaunch the app.
2. Record 10 to 20 seconds of clear speech with a microphone. Stop.
3. Preview should become playable before transcription finishes; the transcript panel should move
   from queued/running to real cues.
4. Click cues at the beginning, middle, and end: playback should seek to each and the active cue
   and overlay caption should track it.
5. Toggle **Captions** off and on. The overlay should hide/show without affecting playback.
6. Confirm `captions.vtt` and `video.captioned.mp4` exist in the recording folder and that
   `ffprobe` shows a subtitle stream in the captioned file.
7. Set `SONDER_WHISPER_BIN=/nonexistent` and relaunch. Record with a mic. Video should be ready
   with a transcript error and a Retry button. Restore the tool, press Retry, and confirm success.
8. Record with no microphone. Transcript panel should show the "quiet take" skipped state.

### D. Mock UI checks

`bun run dev` starts the browser mock bridge. Check:

- [ ] Recorder: toolbar popovers for Screen, Camera, Mic, Layout, Quality; Test toggle; preview,
      recording, stop; auto navigation to preview.
- [ ] Preview: simulated playback, scrubbing, clickable cues, captions overlay, rename, delete.
- [ ] Library: deck navigation with arrow keys and buttons, sort menu, filmstrip, grid toggle,
      rename modal, delete confirmation, empty state after deleting all.
- [ ] Viewport at 1080x720, 1320x860, and 1600x1000. No clipping of the toolbar, orb, or player
      controls.

## Performance and stability targets (to measure)

- 30 to 60 minute 1080p30 recording on representative hardware with no memory growth or dropped
  chunks.
- Audio/video offset within two frames at the end of a 30 minute take.
- CPU headroom for preview at 15 fps when idle; preview disabled does not affect recording.
- Encoder lag is detected and communicated before the UI appears frozen.
- Recovery from forced kill at multiple points: during preview, during recording, during remux.

## CI suggestion

Build and test matrix: `cargo test -p sonder-core` and `bun run build` on Ubuntu, Windows, and
macOS runners; `cargo check -p sonder-tide`; package smoke builds. Capture itself still needs a
real desktop session, so keep a manual hardware checklist per release. None of this is wired up
yet.
