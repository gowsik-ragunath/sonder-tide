# Capture and Encoding Pipeline

This document explains what happens to pixels and samples from device to file, and where the
pipeline deliberately trades features for recording reliability.

## Sources

| Source | Real implementation | Generated ("Test") implementation |
|---|---|---|
| Display | `xcap::Monitor::video_recorder` (Wayland native/portal, X11, ScreenCaptureKit, Windows Graphics Capture/DXGI) | 960x540 animated "screen" scene at 24 fps |
| Camera | FFmpeg V4L2 only (ADR 0004). Tries MJPEG 1280x720, YUYV 1280x720, any format at 1280x720, then the device's current format; emits RGBA at 24 fps, and in screen + camera layouts scales and center-crops directly to the PiP size. Camera-only mode caps at 1280x720 with aspect preserved. Supports YUYV, MJPEG, NV12, YU12/I420, and other FFmpeg-decodable formats | 640x360 animated portrait scene at 24 fps |
| Microphone | `cpal` default input device, downmixed to mono `f32` at the native sample rate | 48 kHz soft two-tone signal with slow swells |

Each configured source gets a worker thread (`capture/screen.rs`, `camera.rs`, `microphone.rs`,
`synthetic.rs`) and a shared slot. Workers treat the stop flag as their only cancellation signal.
Workers are detached instead of joined, because a Wayland portal prompt or a stalled device call
must never block a Tauri command or an encoder finish.

Errors are stored on the slot (`FrameSlot::set_error`, `AudioSlot::set_error`) rather than thrown
away. The engine includes the first current error in every status snapshot; the UI surfaces it as
a note above the toolbar and a stage message. A microphone error does not stop video; the audio
timeline simply pads silence. Starting a recording is refused while a capture error is present
and the affected source has no first frame.

## Frame slots and audio slot

- `FrameSlot` holds `Option<RgbaFrame>`. `RgbaFrame` wraps an `Arc<Vec<u8>>`, so reading and
  cloning the latest frame is a pointer copy. Publishing replaces the previous frame.
- There is no frame queue. A frame older than the next compositor tick is irrelevant; holding the
  latest frame keeps preview and encoding close to live action.
- `AudioSlot` is a `VecDeque<f32>` ring (mono, native rate, default 48 kHz) with capacity of two
  seconds. When full, the oldest samples are dropped. `pull(n)` returns exactly `n` samples,
  padding with zeros if the ring is short, plus an RMS-based level for the UI (0 to 1, scaled by
  4x and clamped).
- The audio sample rate is read from the active device configuration. The engine and FFmpeg use
  that same rate. There is no client-side resampling; whisper receives a 16 kHz WAV extracted by
  FFmpeg.

## Engine clock

```text
frame tick interval (recording) = 1_000_000_000 / 24 ns = 41.667 ms
frame tick interval (preview)   = 66 ms (~15 fps)
```

`session_loop` does not use `tokio::time::interval` or wall-clock deadlines to create media
timestamps. It runs a single loop:

1. Drain session commands (`Begin`, `Stop`) with `try_recv`.
2. If `now >= next_tick`, advance `next_tick` by exactly one tick interval. While recording, a
   tick that is already more than one interval late is filled with the previous encoded NV12
   frame; otherwise the loop reads the latest frame slots, composes, optionally emits a preview
   JPEG, and sends the new NV12 frame. Every tick sends its corresponding microphone slice.
3. Preview-only sessions drop stale ticks instead (reset `next_tick` when far behind), because
   preview is disposable. Recording sessions never reset the clock forward: skipping slots is
   what makes a file play faster than real time.
4. Publish `EngineStatus` at most every 180 ms outside recording and once per second while recording, because the recording UI only shows a seconds timer.
5. Sleep until the next tick, capped at 8 ms so commands remain responsive.

### Real-time pacing

The media clock is anchored to wall time even when the machine cannot render or encode 24 fresh
frames per second. If composition or encoding takes longer than 41.7 ms, the next due tick sends a
duplicate of the previous NV12 frame (and the next audio slice) instead of compressing elapsed
time. Fresh frames resume as soon as the loop catches up. The encoder still receives 24 frames per
second, so the finished file's duration and playback speed stay correct; the only degradation is
briefly repeated visual motion under heavy load. A missed tick is never skipped.

`tests/pacing.rs` records the default 1080p / screen + camera / Balanced configuration for three
seconds and asserts that both the service duration and the `ffprobe` container duration stay
within tolerance of wall time. Before this fix the test measured 3.6 seconds of wall time producing
an 833 ms file, and a user take could play at roughly 2x.

While recording, the frame index `n` (0-based) determines:

```text
video PTS = n / 30
audio target total after frame n = floor((n + 1) * sample_rate / 30)
audio samples for frame n         = target(n) - target(n - 1)
```

For 48 kHz that is 1,600 samples per frame; for 44.1 kHz it alternates between 1,470 samples
exactly (44,100 / 30 = 1,470) and still totals exactly 44,100 after one second. The FFmpeg raw
inputs are constant-rate streams, so exact counts are the only timing information they need.
`elapsed_ms` reported to the UI is `frames_sent * 1000 / 30`, which matches both the encoded file
and wall-clock time when real-time pacing holds.

The current build does not add an explicit pre-roll before the first tick. Audio that has not
arrived by the first tick is represented by silence, and microphone samples arriving slightly
late are consumed on later ticks. This is the first item to validate with real hardware and, if
needed, replace with a short pre-roll without changing the timeline formula.

## Session lifecycle

```text
prepare_preview
  validate config
  cancel previous non-recording session
  start capture workers -> CaptureRuntime
  spawn session thread with command channel and shared status
  return session id immediately

Begin command (engine)
  refuse if already recording, if capture errors exist, or a configured source has no frame yet
  start FfmpegEncoder at <recording dir>/recording.part.mp4
  reset AudioSlot
  phase = Recording

Stop command (engine)
  runtime.stop() -> capture workers begin winding down
  drop both encoder senders -> writer threads exit -> sockets close -> FFmpeg sees EOF
  FfmpegEncoder::finish waits for FFmpeg, keeping the part file on any failure
  reply CaptureOutcome; session thread exits

Service stop
  remux part -> video.mp4 (stream copy + faststart)
  extract poster at 0.6 s
  UPDATE row to ready/transcript pending or skipped
  delete part and FFmpeg log after success
```

`EngineManager` holds at most one `ActiveSession`. `prepare_preview` cancels an earlier preview
implicitly. `cancel_preview` refuses an active recording. `stop_recording` clears the active
session after the engine replies, regardless of success, because the session thread has ended.

### Error paths

- **Capture error before recording**: `Begin` is refused with the error text. Preview keeps
  showing the composed backdrop/hold frames until the user cancels or fixes the source.
- **Capture error during recording**: the status snapshot carries the message; recording
  continues with held frames or silence. The UI shows the note over the live feed and the user
  can stop and save.
- **Encoder send error during recording**: the session marks status `error`, leaves the loop,
  attempts to finish FFmpeg, emits an `Error` snapshot, and stops capture. The service command
  path does not run finalize in this branch, so the row and the part file are left for the next
  launch's recovery pass. This is a known rough edge.
- **FFmpeg finalization failure in `Stop`**: `FfmpegEncoder::finish` keeps the part file. The
  stop command returns an error, the session ends, and the library row remains `recording`.
  `recover_interrupted()` on the next launch remuxes the part file.
- **Application crash or forced kill**: FFmpeg and the UI process die. The part file already has
  `ftyp`, an empty `moov`, and flushed `moof`/`mdat` fragments up to the last fragment written.
  Next launch remuxes it into a faststart MP4.

## FFmpeg input and output

The encoder is started with (conceptually) the following argument vector. `W x H` is 1280x720 or
1920x1080; `RATE` is the active microphone sample rate.

```text
ffmpeg -hide_banner -loglevel warning -nostdin -y \
  -f rawvideo -pix_fmt nv12 -video_size WxH -framerate 30 -i tcp://127.0.0.1:<video_port> \
  -f f32le -ar RATE -ac 1 -i tcp://127.0.0.1:<audio_port> \
  -map 0:v:0 -map 1:a:0 \
  -c:v libx264 -preset ultrafast -tune zerolatency -crf 24 -maxrate 7500k -bufsize 15000k -profile:v high \
  -pix_fmt yuv420p -g 60 -keyint_min 60 -sc_threshold 0 \
  -c:a aac -b:a 160k -ac 2 -ar 48000 \
  -movflags +frag_keyframe+empty_moov+default_base_moof \
  -f mp4 <recording.part.mp4>
```

Notes:

- Rust creates the two listeners on `127.0.0.1:0` before spawning FFmpeg. Writer threads accept
  one connection each with a 15 s timeout. This gives identical behavior on Windows, macOS, and
  Linux without platform named-pipe code (ADR 0002).
- `sync_channel(3)` for video and `sync_channel(8)` for audio provide backpressure. If FFmpeg
  cannot keep up, the engine blocks on `send_video`, which slows the tick loop rather than
  dropping frames. The health consequence is visible as stale capture content; a watchdog is
  pending. Audio chunks are flushed after every write so AAC priming does not add seconds of
  latency.
- FFmpeg connects as a client to the TCP inputs; `stdout` is null and `stderr` goes to
  `recording.part.ffmpeg.log` in the recording folder. The last lines are included in error messages.
- `-sc_threshold 0` and a fixed 2 s GOP make fragment boundaries predictable; fragments are
  emitted at keyframes. A crash loses at most the unflushed tail.
- Audio is always encoded, even when no microphone is configured, as a silent AAC track at
  48 kHz stereo. The UI and library mark such recordings as "no microphone" and skip
  transcription.
- The raw inputs have no timestamps. Sync comes only from the exact 24 fps tick and sample counts.

### Encoder selection and quality presets

`EncoderSettings::from_config` probes hardware H.264 encoders first with a short real encode and
falls back to `libx264` only when none works. Candidates by platform: Linux `h264_nvenc`,
`h264_qsv`, `h264_vaapi`, `h264_amf`; Windows adds `h264_mf`; macOS uses
`h264_videotoolbox`. `SONDER_VIDEO_ENCODER` overrides the choice (set `libx264` to force
software). The result is cached per process and the chosen encoder is logged at session start.
Hardware encoders use average/max bitrate instead of CRF; VAAPI adds `-vaapi_device` and the
`format=nv12,hwupload` filter. The bitrate caps are:

All libx264 presets add `-tune zerolatency` to avoid encoder frame buffering. Because 1080p
must stay real-time on ordinary desktops, 1080p uses faster presets with slightly higher bitrate
caps than 720p:

| Output | Quality | libx264 preset / CRF | Max rate (x264) |
|---|---|---|---|
| 1280x720 | compact | veryfast / 29 | 1,600 kbps |
| 1280x720 | balanced | veryfast / 24 | 3,200 kbps |
| 1280x720 | high | fast / 20 | 5,000 kbps |
| 1920x1080 | compact | ultrafast / 28 | 4,200 kbps |
| 1920x1080 | balanced | ultrafast / 24 | 7,500 kbps |
| 1920x1080 | high | superfast / 21 | 12,000 kbps |

`-bufsize` is twice the max rate. Audio is 160 kbps AAC at 1080p and 128 kbps at 720p.

## Preview stream

- The compositor is always resized to 640x360 and JPEG-encoded at quality 72.
- Preview-only sessions attempt a preview every tick (about 15 fps). Recording sessions do not
  generate preview frames at all: the UI hides the preview canvas and the engine skips stage
  copies, resize, and JPEG encoding on the recording path.
- Frames are delivered to the Tauri layer through a callback into a Tokio broadcast channel
  (capacity 32), then over `/preview/:session_id?token=...` as binary WebSocket messages. Lagging
  clients skip old frames (`RecvError::Lagged`); there is no per-client queue.
- The UI creates an `ImageBitmap` per message, draws it to a canvas, closes the bitmap, and
  ignores malformed or late frames. On preview URL change it closes the socket.
- The browser mock uses `startMockPreview` instead of a socket and paints an animated scene with
  the same 16:9 canvas.

## Audio and transcription handoff

The final MP4 contains AAC stereo 48 kHz audio (a silent track if no microphone was enabled).
For transcription, FFmpeg converts the file's audio to mono 16 kHz signed 16-bit PCM WAV. This
is deliberate: local transcription expects 16 kHz mono and FFmpeg's resampler is more predictable than
feeding native-rate samples to the model. One whisper pass covers the whole file. There is no
chunk boundary or overlap to stitch, so word timing is as accurate as local transcription's segment
timestamps.

## Performance design and remaining gaps

The recording path is designed to stay real-time at 1080p on ordinary desktop hardware:

- Recording runs at 24 fps, giving a 41.7 ms budget per frame. Audio slices are derived from the
  exact same frame index, so 48 kHz audio pulls exactly 2,000 samples per frame.
- Hardware H.264 encoders are probed with a short real encode at session start and used when
  available. `libx264` is only the fallback when no hardware encoder works.
- In screen + camera layouts the camera worker asks FFmpeg to scale and center-crop directly to
  the PiP size, so the compositor does not resize camera frames per tick.
- The compositor uses a dedicated two-thread pool for screen resize and NV12 conversion instead
  of saturating every CPU thread. Shadows are cached, rounded blits are row copies, and border
  drawing is outline-only.
- NV12 conversion works on contiguous rows with integer shifts and no per-pixel division or
  clamping.
- While recording, the UI hides the preview canvas and all toolbar or decorative chrome, disables
  animations and backdrop filters, and updates only a seconds timer. The engine emits status once
  per second during recording instead of every 180 ms and skips preview stage copies and JPEG
  encoding entirely.
- The vendored `xcap` copy caps Linux screen capture at 24 fps before decoding, so 60 Hz desktop
  buffers do not cause extra full-frame allocations and color conversion.
- If a tick is still late, the engine repeats the previous NV12 frame rather than skipping it, so
  output remains at 1x speed. `EngineStatus.freshFrames` and `EngineStatus.repeatedFrames` expose
  how often this happens; the UI does not warn yet.

Caveats:

1. Repeated frames can still rise when the machine is genuinely CPU-starved (several capture and
   encoding apps at once, battery saver, or low-end hardware). Output remains real-time, but
   repeated frames appear as brief freezes in motion.
2. Real microphone audio timing (pre-roll, microphone latency, sample-rate changes) still needs
   deliberate verification on real devices; the pipeline guarantees sample counts, not lip-sync
   tolerance on every device.
3. Add an encoder health watchdog and actionable warning.
4. Route finish errors back into immediate salvage and row update instead of waiting for next
   launch recovery.
5. Longer real-hardware soak tests and long recordings (60+ minutes) are still required.
6. Windows and macOS hardware encoders are auto-probed but have not been verified on real
   hardware.
