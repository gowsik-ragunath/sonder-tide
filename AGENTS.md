# Sonder Tide: Agent and Contributor Guide

Sonder Tide is a local-first screen/camera/microphone recorder. Tauri hosts the UI; a native
Rust engine records, composes, encodes, stores, and transcribes. This file is the map. For the
reasoning behind the architecture, read the docs in the order below.

## Read first

1. [docs/plans/v1-build-plan.md](docs/plans/v1-build-plan.md): locked decisions, milestones, status.
2. [docs/architecture.md](docs/architecture.md): components, threading, ownership, boundaries.
3. [docs/capture-pipeline.md](docs/capture-pipeline.md): frame/audio timing, FFmpeg wire format,
   failure behavior, and invariants.
4. [docs/data-model.md](docs/data-model.md): folders, SQLite schema, commands, events, states.
5. [docs/platform-support.md](docs/platform-support.md): what is verified and what is not.
6. [docs/testing.md](docs/testing.md): how to verify changes without breaking recording.
7. Feature READMEs: `src/features/recorder/README.md`, `src/features/preview/README.md`,
   `src/features/library/README.md`.

ADRs live in [docs/adr/](docs/adr/).

## Commands

```bash
bun install
bun run dev                 # browser-only UI with mock bridge (no native capture)
bun run app:dev             # Tauri desktop app
bun run app:build           # packaged Tauri build
bun run check               # tsc --noEmit
bun run build               # TypeScript check + Vite production build
cargo test -p sonder-core   # fast unit tests plus demo and recovery integration tests
cargo check -p sonder-tide  # Tauri shell compile check
bash scripts/setup-whisper.sh   # pinned local transcription CLI + base model into .tools/
```

Useful environment variables:

- `SONDER_FFMPEG`: FFmpeg binary path (default `ffmpeg` on `PATH`)
- `SONDER_VIDEO_ENCODER`: override H.264 encoder (default: auto-probed hardware, then `libx264`)
- `SONDER_WHISPER_BIN`, `SONDER_WHISPER_MODEL`: explicit local transcription paths
- `SONDER_WHISPER_LANGUAGE`: override the transcription language code (default `auto`)

## Non-negotiable invariants

These are the rules that keep recordings trustworthy. If a change seems to require breaking one,
stop and write an ADR or ask.

1. **Capture callbacks never block on heavy work.** Screen, camera, and microphone workers only
   publish into `FrameSlot` / `AudioSlot`. They never scale, compose, encode, touch the database,
   or run detection.
2. **The engine clock owns time, and recording follows wall time.** `engine/mod.rs` advances
   `next_tick` by exactly one interval per tick while recording and pulls an exact integer number
   of audio samples per tick from the same frame index. If a tick is already more than one
   interval late, repeat the last encoded frame for that tick; never skip a tick or reset
   `next_tick` forward while recording, or the file plays faster than real time. Regression test:
   `crates/sonder-core/tests/pacing.rs`.
3. **Missing input becomes continuity, never gaps.** No new video frame means hold the latest
   frame; no audio means silence for the exact sample count. Dropping frames to catch up is not
   allowed.
4. **Preview is disposable; recording is not.** The preview WebSocket may drop or lag without
   affecting capture. No UI state, WebView timer, or preview socket participates in recording.
5. **FFmpeg only speaks through `encode/`.** Raw streams are raw NV12 video and mono `f32le`
   audio at the microphone's sample rate, carried over loopback TCP bound to 127.0.0.1. The
   recording is fragmented MP4 during capture; finalization is a stream-copy remux.
6. **Failures must leave recoverable files.** On startup, `Recorder::recover_interrupted` remuxes
   leftover `recording.part.mp4` files. Do not add flows that delete a part file before a verified
   `video.mp4` exists.
7. **The database is the library index; folders are the payload.** Every asset served by the
   local media server goes through `Recorder::asset_path`, which whitelists filenames and requires
   a known recording id. Never accept paths from the frontend.
8. **No cloud or shell exposure.** The frontend never invokes FFmpeg, local transcription, or the file
   system. Shell access is not in Tauri capabilities. The local server binds 127.0.0.1 and requires
   a per-run random token.
9. **Transcription never blocks the video.** Captions are final-only. A missing whisper binary,
   model, or a failed pass is a retryable transcript state on a ready recording.
10. **Keep contracts in sync.** Rust `#[serde(rename_all = "camelCase")]` structs in
    `crates/sonder-core` and `src-tauri/src/commands.rs` mirror `src/lib/contracts.ts`. Update both
    together. Update docs in the same change when behavior or schema changes.
11. **No em dashes in product copy, docs, or comments.** Use commas, colons, or parentheses.

## Where to change things

| I need to... | Start here |
|---|---|
| Change a Tauri command or event | `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/contracts.ts`, `src/lib/bridge.ts` |
| Change capture devices or permissions | `crates/sonder-core/src/capture/` (cross-platform adapters in `screen.rs`, `camera.rs`, `microphone.rs`) |
| Change layouts, cards, backgrounds, overlays | `crates/sonder-core/src/compose/mod.rs` |
| Change recording timing or session lifecycle | `crates/sonder-core/src/engine/mod.rs` |
| Change FFmpeg arguments, encoder presets, remux, poster, subtitle mux | `crates/sonder-core/src/encode/mod.rs` |
| Change SQLite schema or recording status | `crates/sonder-core/src/library/mod.rs` |
| Change transcription parse/CLI/VTT | `crates/sonder-core/src/transcript/mod.rs` |
| Change the preview WebSocket or Range media server | `src-tauri/src/server.rs` |
| Change UI behavior | Feature folder under `src/features/`; components use `bridge`, never Tauri directly |
| Change visual tokens or motion | `src/styles/index.css`, shared primitives in `src/components/` |

## Feature boundaries

- `features/recorder`: owns the recorder screen state (`useRecorderController`), live preview
  canvas, toolbar popovers, and generated browser scene. It does not import library or preview
  internals.
- `features/preview`: owns the custom player, transcript panel, preview page state, and rename or
  delete dialogs for a single take.
- `features/library`: owns the deck/grid presentation and library mutations.
- `lib/bridge.ts`: the only place that touches Tauri `invoke` or `listen`. Browser mock behavior
  lives beside the Tauri implementation behind the same `AppBridge` interface.
- Rust: `commands` are thin; real work belongs in `sonder-core`. `server.rs` only transports bytes
  and validates tokens/asset names. `crates/sonder-core` must never depend on Tauri.

## Current gaps (do not mistake for finished work)

- Face/object detection worker and UI are not implemented. `OverlayBox` drawing exists in the
  compositor as the rendering hook. The `detection` config flag is reserved and currently unused.
- Hardware H.264 auto-probing covers VAAPI, NVENC, QSV, AMF, VideoToolbox, and Media
  Foundation, falling back to `libx264`. Only VAAPI on Linux is verified on real hardware here;
  the other paths still need per-OS verification. Set `SONDER_VIDEO_ENCODER=libx264` to force
  software.
- Real capture hardware: Linux display and camera previews are verified in the running app
  (`xcap` for display, FFmpeg/V4L2 only for every camera, no nokhwa on Linux). Camera feeds were
  virtual (YUYV and YU12), not a physical webcam. Real microphone capture and real desktop
  recording still need verification; use `docs/testing.md`. Windows and macOS keep the nokhwa
  camera adapter and are unverified.
- Windows and macOS builds, permissions, and capture behavior are not yet verified.
- No window-close confirmation during an active recording. Leaving the recorder route saves an
  active recording in the background; the window close path relies on crash recovery at next start.
- Package signing, notarization, CI, installers, and license review for distribution are pending.

## Versioning

The app starts at `0.1.0`. Every new user-visible update bumps the patch version: `0.1.1`,
`0.1.2`, and so on. Bump all three files together: `package.json`, the `[workspace.package]`
version in the root `Cargo.toml`, and `src-tauri/tauri.conf.json`. Update `Cargo.lock` with
`cargo check -p sonder-tide` after the bump.

## Definition of done for engine changes

- `cargo test -p sonder-core` passes (fast unit tests plus demo/recovery; heavy pacing and
  transcription probes are ignored by default and run manually with `--ignored`).
- `bun run check` and `bun run build` pass for UI or contract changes.
- A new or changed invariant is documented in `docs/`, not only in code comments.
- If you add a table column or status value: update the schema migration path (currently
  `CREATE TABLE IF NOT EXISTS` for a fresh database), `Recording` mapping, `contracts.ts`, and
  `docs/data-model.md`. Existing user databases will need an `ALTER TABLE` migration before release.
