# Testing

## Automated suites

| Command | What it covers |
|---|---|
| `cargo test -p sonder-core` | Fast unit tests plus the synthetic end-to-end recording and recovery tests. Heavy media probes are ignored by default. |
| `cargo check -p sonder-tide` | Tauri shell compiles with the current core and server code |
| `bun run check` | Strict TypeScript check of the React UI |
| `bun run build` | TypeScript + Vite production bundle |
| `bun run test` | Vitest: format helpers (`src/lib/format.test.ts`) |

The default Rust tests cover:

- config validation and JSON contract naming
- BGRA to RGBA conversion, frame slots, audio ring padding and overflow
- synthetic frame generation and change over time
- NV12 black/white/red values, rounded compositing, camera PiP placement, overlay boxes,
  preview JPEG headers
- audio sample allocation for 48 kHz and 44.1 kHz over 24 frames
- FFmpeg argument construction, live encode through loopback TCP, remux, `ffprobe` verification
  of codec/size/duration, and poster JPEG extraction (skipped when `ffmpeg`/`ffprobe` are absent)
- SQLite create/list/rename/delete, microphone-skipped transcript state, unfinished row query,
  and path-traversal-safe deletion
- whisper JSON parsing, timestamp fallback, WebVTT formatting
- HTTP Range parser cases (unit tests in `src-tauri/src/server.rs`)
- `tests/demo_recording.rs`: synthetic recording lifecycle: preview frame arrives, begin, record
  briefly, stop, remux, poster, row ready, cleanup, and `EngineStatus` phases
- `tests/recovery.rs`: a take interrupted before the service could finalize it leaves a part file
  and a `recording` row; a fresh `Recorder::recover_interrupted` remuxes it to a ready take with
  poster, removes the part, and marks transcription skipped for a silent recording

### Manual probes (ignored by default)

These exercise real time or real media and are deliberately kept out of the default test suite so
running `cargo test` stays lightweight:

- `tests/pacing.rs`: records 1080p screen + camera Balanced for three seconds and checks that the
  encoded container duration tracks wall time, so a slow machine repeats frames instead of
  producing a fast-forward video. Run with
  `cargo test -p sonder-core --test pacing -- --ignored --nocapture`.
- `tests/real_pacing.rs`: opens the real display, camera, and microphone, records 8 seconds to a
  temporary folder, and prints fresh/repeated frames plus per-stage timings from
  `SONDER_DEBUG_STATS=1`. Run with
  `SONDER_DEBUG_STATS=1 cargo test -p sonder-core --test real_pacing -- --ignored --nocapture`.
- `tests/transcription.rs`: swaps speech audio into a demo recording, runs local transcription, checks the
  transcript, VTT, soft-muxed captions, and idempotent retry. Requires local transcription and a model.
  Run with
  `cargo test -p sonder-core --test transcription -- --ignored --nocapture`.

### Manual verification checklist

Use this checklist on real hardware and each target OS:

- Start a preview with a display, camera, and microphone. Confirm the stage shows live frames and
  the device pickers list only usable sources.
- Record for at least 10 seconds, stop, and confirm the preview page plays the file, the poster
  appears, and the timer matches the file duration.
- Confirm **Open folder** opens the recording directory and that `video.mp4`, poster, and
  transcript files are present.
- Rename and delete a take from the library and preview pages.
- With a microphone, confirm final captions appear after transcription. Without one, confirm the
  take is marked no-microphone and transcription is skipped.
- Interrupt the app during recording, restart, and confirm the take is recovered as playable.
- During recording, confirm the stage shows only the static recording panel and timer, and that
  CPU use stays low enough for the machine to remain responsive.

### Platform coverage

Display, camera, microphone, permissions, and packaging behavior vary by OS. See
[platform-support.md](platform-support.md) for the current support matrix and unverified paths.

### Whisper integration check without a Tauri recording

The synthetic microphone is a musical tone, which whisper correctly treats as non-speech. To
verify the CLI and JSON parser against real speech:

```bash
bash scripts/setup-whisper.sh
curl -fsSL -o /tmp/jfk.wav https://github.com/ggml-org/local transcription/raw/master/samples/jfk.wav
.tools/whisper/bin/whisper-cli -m .tools/models/ggml-base-q5_1.bin -f /tmp/jfk.wav \
  -l auto -t 4 -bs 1 -bo 1 -oj -of /tmp/jfk-out -np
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

These steps are partly automated through `cargo test -p sonder-core` (demo and recovery tests).
Keep the manual walkthrough for UI regressions.

1. Open the app. Confirm source defaults populate and the standby stage renders.
2. Click **Test**. Toolbar dots should show Screen, Mic, and Test active if devices were found.
3. Click the record orb. Wait 5 to 10 seconds, then stop.
4. Preview page should open with a poster/video, play, scrub, and show caption overlay after
   transcription. If whisper is not installed, the transcript panel should show a retryable error.
5. Library shows the new take with title, duration, resolution, Voice, and status.
6. Rename it, confirm the deck and preview header update. Delete a throwaway take and confirm.

### B. Real capture on each OS

For each platform, record a 30 to 60 second take with every combination:

- [ ] Screen only, no mic.
- [ ] Camera only, with mic.
- [ ] Screen + camera + mic.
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

- 30 to 60 minute 1080p24 recording on representative hardware with no memory growth or dropped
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
