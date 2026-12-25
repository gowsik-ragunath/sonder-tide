# ADR 0002: Raw media inputs to FFmpeg over loopback TCP

- Date: 2026-12-25
- Status: accepted, implemented

## Context

FFmpeg needs two raw, continuous inputs during recording: video frames (NV12) and microphone
samples (mono `f32le`). Named pipes or FIFOs would work per platform, but Windows named pipes,
Unix FIFOs, and file-descriptor inheritance need separate code and error handling. FFmpeg also
has to open both inputs before it starts reading.

## Decision

Rust binds two TCP listeners on `127.0.0.1:0`, passes their ports to one FFmpeg process as
`tcp://127.0.0.1:<port>` inputs, and spawns two writer threads that accept one connection each.
The writers copy chunks from bounded `sync_channel`s: capacity 3 for video and 8 for audio.
Audio chunks are flushed after each write.

Backpressure is intentional: when FFmpeg is slow, `send_video` blocks the engine tick instead of
dropping frames. This preserves the exact 30 fps and sample-count timeline at the cost of capture
freshness. Failure/timeout paths leave the fragmented part file for recovery.

## Consequences

- One code path for Windows, macOS, and Linux.
- The inputs are raw and timestamp-free. Sync depends entirely on the engine emitting one frame
  and the exact number of samples per tick (documented in `docs/capture-pipeline.md`).
- The listeners are bound to loopback on ephemeral ports and exist only for the lifetime of one
  encoder. No authentication is added at this layer because only local processes can connect and
  the stream is raw video/audio that FFmpeg expects immediately; the threat model for loopback
  port squatting is minimal but can be tightened by binding before FFmpeg starts (already done)
  and using random ports (already done).
- FFmpeg CLI options are simple and inspectable in logs. A future in-process libav encoder can
  replace this module without changing the engine.
