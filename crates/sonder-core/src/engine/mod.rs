//! Recording session orchestration.
//!
//! `EngineManager` owns at most one live capture session at a time. A session
//! starts as a preview and can be promoted to a recording without reopening
//! devices (important on Linux, where reopening a display means another system
//! picker). Commands and status travel through channels; the Tauri layer only
//! translates between those channels and UI events.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::capture::CaptureRuntime;
use crate::compose::{Compositor, PreviewEncoder};
use crate::config::RecordingConfig;
use crate::encode::{EncoderSettings, FfmpegEncoder};

const FPS: u64 = 24;
const PREVIEW_QUALITY: u8 = 72;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EnginePhase {
    Starting,
    Preview,
    Recording,
    Stopping,
    Error,
    Idle,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub session_id: String,
    pub phase: EnginePhase,
    pub elapsed_ms: u64,
    pub recording_id: Option<String>,
    pub level: f32,
    pub message: Option<String>,
    pub has_screen: bool,
    pub has_camera: bool,
    pub has_microphone: bool,
    pub screen_ready: bool,
    pub camera_ready: bool,
    pub frames: u64,
    /// Ticks that composed a fresh stage image.
    pub fresh_frames: u64,
    /// Ticks filled with the previous frame because the pipeline was late.
    /// Any repeated frame means the output stayed real-time but briefly froze.
    pub repeated_frames: u64,
}

#[derive(Clone, Debug)]
pub struct PreviewFrame {
    pub session_id: String,
    pub jpeg: Vec<u8>,
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub struct CaptureOutcome {
    pub recording_id: String,
    pub part_path: PathBuf,
    pub duration_ms: u64,
    pub frames: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub has_microphone: bool,
}

type StatusCallback = Arc<dyn Fn(EngineStatus) + Send + Sync>;
type PreviewCallback = Arc<dyn Fn(PreviewFrame) + Send + Sync>;

enum SessionCommand {
    Begin {
        recording_id: String,
        part_path: PathBuf,
        reply: SyncSender<Result<()>>,
    },
    Stop {
        reply: SyncSender<Result<CaptureOutcome>>,
    },
}

struct ActiveSession {
    session_id: String,
    config: RecordingConfig,
    commands: Sender<SessionCommand>,
    status: Arc<Mutex<EngineStatus>>,
    cancel: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
}

pub struct EngineManager {
    active: Mutex<Option<ActiveSession>>,
    status_cb: StatusCallback,
    preview_cb: PreviewCallback,
}

impl EngineManager {
    pub fn new(
        status_cb: impl Fn(EngineStatus) + Send + Sync + 'static,
        preview_cb: impl Fn(PreviewFrame) + Send + Sync + 'static,
    ) -> Self {
        Self {
            active: Mutex::new(None),
            status_cb: Arc::new(status_cb),
            preview_cb: Arc::new(preview_cb),
        }
    }

    /// Start capture workers and the preview compositor for `config`. Any
    /// previous preview is cancelled first. The returned id addresses the
    /// preview WebSocket and later commands.
    pub fn prepare_preview(&self, config: RecordingConfig) -> Result<String> {
        config.validate()?;
        self.cancel_any()?;

        let runtime = CaptureRuntime::start(&config)?;
        let session_id = format!("s_{}", Uuid::new_v4().simple());
        let cancel = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let initial = EngineStatus {
            session_id: session_id.clone(),
            phase: EnginePhase::Starting,
            elapsed_ms: 0,
            recording_id: None,
            level: 0.0,
            message: None,
            has_screen: config.has_screen(),
            has_camera: config.has_camera(),
            has_microphone: config.has_microphone(),
            screen_ready: false,
            camera_ready: false,
            frames: 0,
            fresh_frames: 0,
            repeated_frames: 0,
        };
        let status = Arc::new(Mutex::new(initial));
        let (tx, rx) = mpsc::channel();

        {
            let session_id = session_id.clone();
            let loop_config = config.clone();
            let status = Arc::clone(&status);
            let cancel = Arc::clone(&cancel);
            let alive = Arc::clone(&alive);
            let status_cb = Arc::clone(&self.status_cb);
            let preview_cb = Arc::clone(&self.preview_cb);
            thread::Builder::new()
                .name("sonder-engine".into())
                .spawn(move || {
                    session_loop(
                        session_id,
                        loop_config,
                        runtime,
                        rx,
                        status,
                        cancel,
                        alive,
                        status_cb,
                        preview_cb,
                    );
                })
                .map_err(|error| anyhow!("could not start engine thread: {error}"))?;
        }

        *self.active.lock() = Some(ActiveSession {
            session_id: session_id.clone(),
            config,
            commands: tx,
            status,
            cancel,
            alive,
        });
        Ok(session_id)
    }

    pub fn session_config(&self, session_id: &str) -> Option<RecordingConfig> {
        let active = self.active.lock();
        active
            .as_ref()
            .filter(|session| {
                session.session_id == session_id && session.alive.load(Ordering::Relaxed)
            })
            .map(|session| session.config.clone())
    }

    /// Promote the active preview to a recording. `recording_id` and
    /// `part_path` come from the library/service layer.
    pub fn begin_recording(
        &self,
        session_id: &str,
        recording_id: &str,
        part_path: &Path,
    ) -> Result<()> {
        let tx = self.active_sender(session_id)?;
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(SessionCommand::Begin {
            recording_id: recording_id.to_string(),
            part_path: part_path.to_path_buf(),
            reply: reply_tx,
        })
        .map_err(|_| anyhow!("The preview session has already ended."))?;
        reply_rx
            .recv_timeout(Duration::from_secs(30))
            .map_err(|_| anyhow!("Timed out while starting the encoder."))?
    }

    /// Stop capture and finish the encoder. Blocks until FFmpeg has closed the
    /// fragmented file so the caller can immediately remux it.
    pub fn stop_recording(&self, session_id: &str) -> Result<CaptureOutcome> {
        let tx = self.active_sender(session_id)?;
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(SessionCommand::Stop { reply: reply_tx })
            .map_err(|_| anyhow!("The recording session has already ended."))?;
        let result = reply_rx
            .recv_timeout(Duration::from_secs(120))
            .map_err(|_| anyhow!("Timed out while finalizing the recording."))?;
        {
            let mut active = self.active.lock();
            if active
                .as_ref()
                .is_some_and(|session| session.session_id == session_id)
            {
                *active = None;
            }
        }
        result
    }

    /// Cancel a preview-only session. Refuses to cancel an active recording.
    pub fn cancel_preview(&self, session_id: &str) -> Result<()> {
        let mut active = self.active.lock();
        let Some(session) = active.as_ref() else {
            return Ok(());
        };
        if session.session_id != session_id {
            return Ok(());
        }
        if session.status.lock().phase == EnginePhase::Recording {
            return Err(anyhow!(
                "This session is recording. Stop and save it instead."
            ));
        }
        session.cancel.store(true, Ordering::Relaxed);
        *active = None;
        Ok(())
    }

    pub fn current_session_id(&self) -> Option<String> {
        let active = self.active.lock();
        active.as_ref().and_then(|session| {
            if session.alive.load(Ordering::Relaxed) {
                Some(session.session_id.clone())
            } else {
                None
            }
        })
    }

    fn active_sender(&self, session_id: &str) -> Result<Sender<SessionCommand>> {
        let active = self.active.lock();
        let Some(session) = active.as_ref().filter(|s| s.session_id == session_id) else {
            return Err(anyhow!("No active session matches that id."));
        };
        if !session.alive.load(Ordering::Relaxed) {
            return Err(anyhow!("The session has already ended."));
        }
        Ok(session.commands.clone())
    }

    fn cancel_any(&self) -> Result<()> {
        let mut active = self.active.lock();
        if let Some(session) = active.as_ref() {
            let status = session.status.lock();
            if session.alive.load(Ordering::Relaxed) && status.phase == EnginePhase::Recording {
                return Err(anyhow!(
                    "A recording is already in progress. Stop and save it first."
                ));
            }
            session.cancel.store(true, Ordering::Relaxed);
        }
        *active = None;
        Ok(())
    }
}

impl Drop for EngineManager {
    fn drop(&mut self) {
        if let Some(session) = self.active.lock().take() {
            session.cancel.store(true, Ordering::Relaxed);
        }
    }
}

struct RecState {
    recording_id: String,
    part_path: PathBuf,
    frame_index: u64,
    level: f32,
    frames_sent: u64,
    fresh_frames: u64,
    repeated_frames: u64,
    screen_start_count: u64,
    camera_start_count: u64,
    composite_us: u64,
    nv12_us: u64,
    send_us: u64,
    timing_samples: u64,
}

#[allow(clippy::too_many_arguments)]
fn session_loop(
    session_id: String,
    config: RecordingConfig,
    runtime: CaptureRuntime,
    commands: Receiver<SessionCommand>,
    status: Arc<Mutex<EngineStatus>>,
    cancel: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    status_cb: StatusCallback,
    preview_cb: PreviewCallback,
) {
    let (width, height) = config.resolution.dimensions();
    let mut compositor = match Compositor::new(width, height) {
        Ok(compositor) => compositor,
        Err(error) => {
            let mut guard = status.lock();
            guard.phase = EnginePhase::Error;
            guard.message = Some(format!("Could not initialize compositor: {error}"));
            let snapshot = guard.clone();
            drop(guard);
            status_cb(snapshot);
            alive.store(false, Ordering::Relaxed);
            return;
        }
    };

    let mut phase = EnginePhase::Preview;
    {
        let mut guard = status.lock();
        guard.phase = phase;
        let snapshot = guard.clone();
        drop(guard);
        status_cb(snapshot);
    }

    let mut encoder: Option<FfmpegEncoder> = None;
    let mut rec: Option<RecState> = None;
    let mut last_nv12: Option<Vec<u8>> = None;
    let mut last_status = Instant::now() - Duration::from_secs(2);
    let mut last_reported_error: Option<String> = None;
    let preview_interval = Duration::from_millis(66);
    let frame_interval = Duration::from_nanos(1_000_000_000 / FPS);
    let mut next_tick = Instant::now();

    // Preview resizing and JPEG encoding happen on their own thread. A full
    // 1080p stage copy is sent through a depth-1 channel; if the worker is
    // still busy the next preview is simply dropped. This keeps ~8 ms of JPEG
    // work and its spikes off the recording path.
    let (preview_tx, preview_rx) = mpsc::sync_channel::<Vec<u8>>(1);
    let preview_worker = {
        let callback = Arc::clone(&preview_cb);
        let worker_session = session_id.clone();
        thread::Builder::new()
            .name("sonder-preview".into())
            .spawn(move || {
                let mut encoder = PreviewEncoder::new();
                let mut seq = 0u64;
                while let Ok(stage) = preview_rx.recv() {
                    if let Ok(jpeg) = encoder.encode(&stage, width, height, PREVIEW_QUALITY) {
                        callback(PreviewFrame {
                            session_id: worker_session.clone(),
                            jpeg: jpeg.to_vec(),
                            seq,
                        });
                        seq += 1;
                    }
                }
            })
            .ok()
    };

    'main: loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        // Commands are handled between ticks. `Begin` starts FFmpeg while
        // capture continues; `Stop` finalizes and returns from the loop.
        loop {
            match commands.try_recv() {
                Ok(SessionCommand::Begin {
                    recording_id,
                    part_path,
                    reply,
                }) => {
                    if rec.is_some() {
                        let _ = reply.send(Err(anyhow!("The session is already recording.")));
                        continue;
                    }
                    if let Some(error) = runtime.video_errors().into_iter().next() {
                        let _ = reply.send(Err(anyhow!(error)));
                        continue;
                    }
                    let missing_screen = runtime.screen.is_some() && !runtime.screen_ready();
                    let missing_camera = runtime.camera.is_some() && !runtime.camera_ready();
                    if missing_screen || missing_camera {
                        let _ = reply.send(Err(anyhow!(
                            "Waiting for the selected sources to deliver their first frame."
                        )));
                        continue;
                    }
                    let settings =
                        EncoderSettings::from_config(&config, runtime.audio.sample_rate());
                    match FfmpegEncoder::start(&part_path, &settings) {
                        Ok(started) => {
                            runtime.audio.reset();
                            encoder = Some(started);
                            last_nv12 = None;
                            rec = Some(RecState {
                                recording_id: recording_id.clone(),
                                part_path,
                                frame_index: 0,
                                level: 0.0,
                                frames_sent: 0,
                                fresh_frames: 0,
                                repeated_frames: 0,
                                screen_start_count: runtime
                                    .screen
                                    .as_ref()
                                    .map(|slot| slot.published_count())
                                    .unwrap_or(0),
                                camera_start_count: runtime
                                    .camera
                                    .as_ref()
                                    .map(|slot| slot.published_count())
                                    .unwrap_or(0),
                                composite_us: 0,
                                nv12_us: 0,
                                send_us: 0,
                                timing_samples: 0,
                            });
                            phase = EnginePhase::Recording;
                            last_reported_error = None;
                            next_tick = Instant::now();
                            {
                                let mut guard = status.lock();
                                guard.phase = phase;
                                guard.recording_id = Some(recording_id);
                                guard.message = None;
                            }
                            let _ = reply.send(Ok(()));
                        }
                        Err(error) => {
                            let _ = reply.send(Err(error));
                        }
                    }
                }
                Ok(SessionCommand::Stop { reply }) => {
                    let Some(state) = rec.take() else {
                        let _ = reply.send(Err(anyhow!("The session is not recording.")));
                        continue;
                    };
                    if std::env::var_os("SONDER_DEBUG_STATS").is_some() {
                        let total = (state.fresh_frames + state.repeated_frames).max(1);
                        let samples = state.timing_samples.max(1) as f64;
                        let screen_published = runtime
                            .screen
                            .as_ref()
                            .map(|slot| {
                                slot.published_count()
                                    .saturating_sub(state.screen_start_count)
                            })
                            .unwrap_or(0);
                        let camera_published = runtime
                            .camera
                            .as_ref()
                            .map(|slot| {
                                slot.published_count()
                                    .saturating_sub(state.camera_start_count)
                            })
                            .unwrap_or(0);
                        eprintln!(
                            "[sonder] recording stats: frames={} fresh={} repeated={} repeated_ratio={:.1}% duration_ms={} avg_composite_ms={:.1} avg_nv12_ms={:.1} avg_send_ms={:.1} screen_published={} camera_published={}",
                            state.frames_sent,
                            state.fresh_frames,
                            state.repeated_frames,
                            state.repeated_frames as f64 / total as f64 * 100.0,
                            state.frames_sent * 1000 / FPS,
                            state.composite_us as f64 / samples / 1000.0,
                            state.nv12_us as f64 / samples / 1000.0,
                            state.send_us as f64 / samples / 1000.0,
                            screen_published,
                            camera_published,
                        );
                    }
                    runtime.stop();
                    phase = EnginePhase::Stopping;
                    {
                        let mut guard = status.lock();
                        guard.phase = phase;
                        guard.elapsed_ms = state.frames_sent * 1000 / FPS;
                        guard.frames = state.frames_sent;
                        guard.fresh_frames = state.fresh_frames;
                        guard.repeated_frames = state.repeated_frames;
                        guard.recording_id = Some(state.recording_id.clone());
                        let snapshot = guard.clone();
                        drop(guard);
                        status_cb(snapshot);
                    }
                    let finish_result = match encoder.take() {
                        Some(encoder) => encoder.finish(),
                        None => Ok(()),
                    };
                    let outcome = finish_result.map(|_| CaptureOutcome {
                        recording_id: state.recording_id,
                        part_path: state.part_path,
                        duration_ms: state.frames_sent * 1000 / FPS,
                        frames: state.frames_sent,
                        width,
                        height,
                        fps: FPS as u32,
                        has_microphone: config.has_microphone(),
                    });
                    let _ = reply.send(outcome);
                    break 'main;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'main,
            }
        }

        let now = Instant::now();
        let recording = rec.is_some();
        if now >= next_tick {
            let interval = if recording {
                frame_interval
            } else {
                preview_interval
            };

            if recording {
                // Advance the media clock by exactly one frame. If we are already
                // more than one interval late, fill this tick with the previous
                // NV12 frame instead of skipping it. Every wall-clock frame still
                // reaches the encoder, so the finished file plays at 1x even when
                // capture, composition, or encoding dips below real time. Fresh
                // content resumes as soon as the pipeline catches up.
                let late = now >= next_tick + interval;
                next_tick += interval;
                let repeated = late && last_nv12.is_some();
                let mut stage_timings = (0u64, 0u64);

                if !repeated {
                    let composite_started = Instant::now();
                    let screen = runtime.screen.as_ref().and_then(|slot| slot.latest());
                    let camera = runtime.camera.as_ref().and_then(|slot| slot.latest());
                    let _ = compositor.composite(
                        screen.as_ref(),
                        camera.as_ref(),
                        config.has_camera(),
                        config.pip_corner,
                        &[],
                    );

                    // The UI hides live preview during recording, so skip the
                    // preview stage copy and JPEG work on the recording path.
                    let composite_us = composite_started.elapsed().as_micros() as u64;
                    let nv12_started = Instant::now();
                    last_nv12 = Some(compositor.nv12().to_vec());
                    let nv12_us = nv12_started.elapsed().as_micros() as u64;
                    stage_timings = (composite_us, nv12_us);
                }

                if let Some(state) = rec.as_mut() {
                    let rate = runtime.audio.sample_rate();
                    let want = samples_for_frame(rate, state.frame_index, FPS as u32);
                    let (mut chunk, level) = runtime.audio.pull(want);
                    if chunk.len() != want {
                        chunk.resize(want, 0.0);
                    }
                    let Some(active_encoder) = encoder.as_ref() else {
                        break;
                    };
                    let frame = match last_nv12.as_deref() {
                        Some(frame) => frame,
                        None => break,
                    };
                    let send_started = Instant::now();
                    if let Err(error) = active_encoder.send_video(frame) {
                        let message = format!("Encoder input failed: {error}");
                        mark_error(&status, &message);
                        break;
                    }
                    if let Err(error) = active_encoder.send_audio(&chunk) {
                        let message = format!("Encoder audio input failed: {error}");
                        mark_error(&status, &message);
                        break;
                    }
                    let send_us = send_started.elapsed().as_micros() as u64;
                    state.level = level;
                    state.frames_sent += 1;
                    state.frame_index += 1;
                    if repeated {
                        state.repeated_frames += 1;
                    } else {
                        state.fresh_frames += 1;
                        state.composite_us += stage_timings.0;
                        state.nv12_us += stage_timings.1;
                        state.send_us += send_us;
                        state.timing_samples += 1;
                    }
                }
            } else {
                next_tick += interval;
                if next_tick + interval * 3 < now {
                    next_tick = now + interval;
                }
                let screen = runtime.screen.as_ref().and_then(|slot| slot.latest());
                let camera = runtime.camera.as_ref().and_then(|slot| slot.latest());
                let _ = compositor.composite(
                    screen.as_ref(),
                    camera.as_ref(),
                    config.has_camera(),
                    config.pip_corner,
                    &[],
                );
                let _ = preview_tx.try_send(compositor.stage_copy());
            }
        }

        let capture_error = runtime.errors().into_iter().next();
        if capture_error != last_reported_error {
            last_reported_error = capture_error;
        }

        // While recording the UI only shows a seconds timer, so emit status
        // once per second instead of waking the WebView every 180 ms.
        let status_interval = if rec.is_some() {
            Duration::from_millis(1000)
        } else {
            Duration::from_millis(180)
        };
        if now.duration_since(last_status) >= status_interval {
            last_status = now;
            let snapshot = build_status(
                &session_id,
                phase,
                &config,
                &runtime,
                rec.as_ref(),
                last_reported_error.clone(),
            );
            *status.lock() = snapshot.clone();
            status_cb(snapshot);
        }

        let sleep_for = next_tick.saturating_duration_since(Instant::now());
        if !sleep_for.is_zero() {
            thread::sleep(sleep_for.min(Duration::from_millis(8)));
        }
    }

    drop(preview_tx);
    if let Some(worker) = preview_worker {
        let _ = worker.join();
    }
    runtime.stop();

    // Reached on cancel, disconnect, or encoder failure while recording.
    if let Some(state) = rec.take() {
        let earlier_error = status.lock().message.clone();
        if let Some(encoder) = encoder.take() {
            let final_message = match encoder.finish() {
                Ok(()) => earlier_error.unwrap_or_else(|| {
                    "Recording ended unexpectedly. The partial file was kept for recovery."
                        .to_string()
                }),
                Err(error) => format!("Recording encoder failed: {error}"),
            };
            let snapshot = build_status(
                &session_id,
                EnginePhase::Error,
                &config,
                &runtime,
                Some(&state),
                Some(final_message),
            );
            *status.lock() = snapshot.clone();
            status_cb(snapshot);
        }
    }
    alive.store(false, Ordering::Relaxed);
}

fn build_status(
    session_id: &str,
    phase: EnginePhase,
    config: &RecordingConfig,
    runtime: &CaptureRuntime,
    rec: Option<&RecState>,
    message: Option<String>,
) -> EngineStatus {
    EngineStatus {
        session_id: session_id.to_string(),
        phase,
        elapsed_ms: rec.map(|state| state.frame_index * 1000 / FPS).unwrap_or(0),
        recording_id: rec.map(|state| state.recording_id.clone()),
        level: rec.map(|state| state.level).unwrap_or(0.0),
        message,
        has_screen: config.has_screen(),
        has_camera: config.has_camera(),
        has_microphone: config.has_microphone(),
        screen_ready: runtime.screen_ready(),
        camera_ready: runtime.camera_ready(),
        frames: rec.map(|state| state.frames_sent).unwrap_or(0),
        fresh_frames: rec.map(|state| state.fresh_frames).unwrap_or(0),
        repeated_frames: rec.map(|state| state.repeated_frames).unwrap_or(0),
    }
}

fn mark_error(status: &Arc<Mutex<EngineStatus>>, message: &str) {
    let mut snapshot = status.lock();
    snapshot.phase = EnginePhase::Error;
    snapshot.message = Some(message.to_string());
}

fn samples_for_frame(rate: u32, frame_index: u64, fps: u32) -> usize {
    let rate = rate as u64;
    let fps = fps.max(1) as u64;
    let before = frame_index * rate / fps;
    let after = (frame_index + 1) * rate / fps;
    (after - before) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_sample_allocation_tracks_exact_rate() {
        let mut total = 0usize;
        for frame in 0..30 {
            total += samples_for_frame(48_000, frame, 30);
        }
        assert_eq!(total, 48_000);
        let mut total = 0usize;
        for frame in 0..30 {
            total += samples_for_frame(44_100, frame, 30);
        }
        assert_eq!(total, 44_100);
    }
}
