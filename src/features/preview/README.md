# Preview Feature

The preview page at `/recordings/:id` plays a finished take, shows its transcript on the left,
and exposes captions, rename, and delete.

## Public surface

- `PreviewPage` is the route element. Other files are feature-private.

## Files

| File | Responsibility |
|---|---|
| `PreviewPage.tsx` | Page layout, header, status badge, player container, transcript rail, action pill, rename and delete dialogs, caption toggle state |
| `useRecording.ts` | Loads `RecordingDetail`, listens to `library://changed`, polls while a transcript is pending or running |
| `VideoPlayer.tsx` | Custom HTML video controls and simulated mock playback: play/pause, scrubber, Range-backed local video, caption overlay, transcript seek requests |
| `TranscriptPanel.tsx` | Header status, clickable cues with active highlight, loading skeleton, skipped, error and no-transcript states, retry action |
| `README.md` | This file |

## Behavior

- The video URL is requested from the bridge (`video.mp4`). In Tauri it is a tokenized loopback
  URL served by `src-tauri/src/server.rs` with Range support; in the browser mock it is a
  `mock://` URL that renders `MockPoster` and advances a simulated timeline.
- Clicking a transcript cue sets a `SeekRequest { seconds, nonce }` in `PreviewPage`. The player
  applies it, plays, and reports time back through `onTime(seconds)`. The page derives the active
  cue from `playheadMs`.
- `captionsOn` defaults to true. It is disabled until `transcriptStatus === "ready"` and segments
  exist. The overlay uses the active cue at `playheadMs`; it is part of the player, not a DOM
  `<track>`, so it never reloads the video when captions arrive.
- A recording with no microphone, or a skipped transcript, shows the "quiet take" state. A missing
  tool, failed model, or failed whisper pass shows the error state with Retry. Retrying calls
  `retry_transcription` with the stored language preference and refreshes; the backend deduplicates
  queued or running jobs and runs one transcription at a time.
- `hasVideo` false or status `error` shows `UnavailableStage` with the recorded error. Recording
  and finalizing statuses show a waiting message; in practice the recorder navigates only after
  finalization.
- Rename uses the shared `Modal`, updates local detail optimistically from the returned row, and
  refreshes through the library event as well. Delete confirms, calls `delete_recording`, and
  navigates back to `/library`.
- **Open folder** calls `reveal_recording` to show the recording's files in the system file
  manager. In the browser mock it shows an explanatory notice instead.
- For real video, a transcript seek before metadata is ready is stored in a ref and applied in
  `onLoadedMetadata`. `onTime` is throttled for mock playback (every 80 ms plus forced updates on
  seek/end) so the transcript page does not rerender at 60 fps.

## Gotchas

- The route is remounted per recording id because `VideoPlayer` is keyed by `recording.id` in
  `PreviewPage`; do not remove the key without also resetting player state on id change.
- `useRecording` polls every 2.5 s only while transcript status is pending/running, as a fallback
  for missed events. Real-time updates come from `library://changed`.
- Do not make transcript rows follow the playhead automatically. Scrolling is user-driven; only
  a clicked row is brought into view.
- The mock player's timeline is cosmetic. It must not be treated as evidence that real video
  playback or Range handling works.

## Tests

- Rust: VTT/timestamp/JSON parser tests; media server Range parser tests.
- Manual: `docs/testing.md` sections B and C (real playback, transcripts) and D (mock UI).
