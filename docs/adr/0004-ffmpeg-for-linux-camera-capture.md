# ADR 0004: FFmpeg for all Linux camera capture

- Date: 2026-12-25
- Status: accepted, implemented on Linux; Windows/macOS migration pending verification

## Context

The first implementation opened cameras with nokhwa and added an FFmpeg V4L2 fallback only after
nokhwa failed. Two real defects came from that split:

1. Nokhwa's format list only includes MJPEG, YUYV, NV12, and raw RGB. Planar YU12/I420, common
   for `v4l2loopback`, OBS-style virtual cameras, and some capture devices, cannot be opened at
   all. The app first showed a camera that failed on selection, then failed again when a live
   YU12 camera appeared.
2. Maintaining two capture paths meant two format-negotiation behaviours, two error shapes, and
   extra Linux dependencies (nokhwa, mozjpeg, v4l bindings) for a job FFmpeg already does.

FFmpeg is already a hard requirement for every recording, so using it for camera input adds no
new runtime dependency.

## Decision

On Linux, camera capture is FFmpeg over V4L2 only. Nokhwa is removed from the Linux build.

- **Enumeration:** scan `/dev/video*`, read labels from `/sys/class/video4linux/videoN/name`, and
  keep a node only if ffprobe can open it as a V4L2 capture stream within 2.5 seconds. Idle
  output-only `v4l2loopback` nodes are hidden. The Camera popover rescans when opened and has a
  Rescan button when empty.
- **Opening:** try input preference attempts in order with an ffprobe preflight: MJPEG 1280x720
  at 24 fps, YUYV 1280x720 at 24 fps, any format at 1280x720, then the device's current format
  with no input options. The first attempt that opens is used for capture.
- **Frames:** FFmpeg applies `fps=30,scale=W:H:flags=bilinear,format=rgba` with dimensions capped
  at 1280x720, never upscaled, aspect ratio preserved, and outputs raw RGBA on stdout. Frames are
  published into the same `FrameSlot` as before; the engine and compositor are unchanged.
- **Failure:** FFmpeg/ffprobe timeouts and errors become camera worker errors with the device id
  and reason. Capture stops by setting the worker stop flag; the FFmpeg child is killed and
  reaped when the read loop exits.

Windows and macOS keep the nokhwa adapter (`camera/nokhwa_backend.rs`) for now. Their
cross-platform crate path compiles unchanged, but FFmpeg-only capture there needs DirectShow and
AVFoundation device-list parsing, safe handling of device names, and verification of camera
permission prompts for a spawned ffmpeg process. That cannot be validated in a Linux-only
environment, so it stays out of this change.

## Alternatives considered

- **Keep nokhwa-first with FFmpeg fallback:** rejected for Linux. It leaves two paths and still
  hides unsupported cameras during enumeration unless every probe duplicates the fallback.
- **FFmpeg-only on all three platforms immediately:** desirable for consistency, deferred until
  Windows and macOS hardware are available to verify enumeration and TCC/privacy behaviour.
- **Hand-written V4L2 ioctl capture in Rust:** more code and format decoders to maintain. FFmpeg
  already covers every V4L2 format and the scaling/colour conversion.

## Consequences

- Linux supports every format FFmpeg's V4L2 input can decode, including YU12/I420.
- Linux no longer compiles nokhwa or its dependencies, reducing build time and binary size.
- Camera input on Linux now requires `ffmpeg` and `ffprobe` on PATH (or `SONDER_FFMPEG`,
  `SONDER_FFPROBE`); both are already part of the runtime prerequisites.
- FFmpeg adds one process hop and a raw RGBA pipe for camera frames. Output is capped at 720p, so
  the measured overhead is acceptable for both PiP and camera-only layouts.
- Windows and macOS remain on nokhwa until a follow-up can test FFmpeg device enumeration on real
  machines. The backend boundary is one module swap in `camera/mod.rs`.
