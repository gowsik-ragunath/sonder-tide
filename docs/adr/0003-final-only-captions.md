# ADR 0003: Final-only captions and no MediaRecorder-style chunk jobs

- Date: 2026-12-25
- Status: accepted

## Context

The original concept was to record 10 s or 30 s MediaRecorder chunks, transcode each one in
parallel while recording, and transcribe chunks for live captions. The user was open to final
transcription at the end if chunked captions proved imperfect.

During design it became clear that MediaRecorder blobs are stream fragments, not standalone
videos, so per-chunk transcoding requires FFmpeg to treat them as one continuous input. With a
native engine, encoding is continuous from the first frame regardless.

## Decision

- Captions are final-only. No provisional or live transcription runs during recording.
- Video is encoded once while recording, into a fragmented MP4. There are no separate 10 s/30 s
  transcode or transcribe jobs.
- After stop, the file is remuxed without re-encoding. One local transcription pass runs over the full
  audio track.
- Subtitles are written as `captions.vtt`, soft-muxed into `video.captioned.mp4`, and used as a
  sidecar by the in-app player for its overlay. Burned-in subtitle export remains a future option.

## Consequences

- Captions do not compete with recording for CPU and cannot have boundary errors, duplicated
  words, or per-chunk timestamp offsets.
- The transcript panel shows a clear waiting state while the single pass runs, and the video is
  playable before the transcript is ready.
- Users who want live captions will need a separate streaming ASR milestone with a sliding
  window, overlap handling, and a defined reconciliation policy.
