//! Manual real-capture pacing and smoothness probe.
//!
//! Ignored by default because it opens the real display, camera, and microphone.
//! Run with:
//!   SONDER_DEBUG_STATS=1 cargo test -p sonder-core --test real_pacing -- --ignored --nocapture
//!
//! It records into a temporary directory, prints fresh/repeated frame counts and
//! per-stage timings from the engine, and deletes everything on drop.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sonder_core::capture::list_devices;
use sonder_core::config::{PipCorner, Quality, RecordingConfig, Resolution};
use sonder_core::engine::EngineManager;
use sonder_core::library::{Library, RecordingStatus};
use sonder_core::media::ToolPaths;
use sonder_core::service::Recorder;

#[test]
#[ignore = "requires a real display, camera, and microphone; records to a temp folder"]
fn real_screen_camera_microphone_pacing() {
    let devices = list_devices();
    let Some(screen) = devices.screens.first() else {
        eprintln!("skipping real pacing probe: no display found");
        return;
    };
    let Some(camera) = devices.cameras.first() else {
        eprintln!("skipping real pacing probe: no usable camera found");
        return;
    };
    let microphone = devices.microphones.first();
    eprintln!(
        "real sources: screen={} camera={} microphone={}",
        screen.label,
        camera.label,
        microphone.map(|m| m.label.as_str()).unwrap_or("none")
    );

    let config = RecordingConfig {
        use_demo: false,
        screen_source: Some(screen.id.clone()),
        camera_source: Some(camera.id.clone()),
        microphone_source: microphone.map(|m| m.id.clone()),
        resolution: Resolution::P1080,
        quality: Quality::Balanced,
        pip_corner: PipCorner::BottomRight,
        detection: false,
        transcription_language: None,
        screen_capture_mode: Default::default(),
    };

    let temp = tempfile::tempdir().unwrap();
    let library = Library::open(temp.path()).unwrap();
    let (status_tx, status_rx) = mpsc::channel();
    let (preview_tx, _preview_rx) = mpsc::channel();
    let engine = EngineManager::new(
        move |status| {
            let _ = status_tx.send(status);
        },
        move |frame| {
            let _ = preview_tx.send(frame);
        },
    );
    let tools = ToolPaths {
        ffmpeg: std::env::var_os("SONDER_FFMPEG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffmpeg")),
        whisper_bin: None,
        whisper_model: None,
    };
    let recorder = Recorder::new(library, engine, tools);
    let session = recorder.prepare_preview(config).unwrap();

    // Wait for both real video sources to deliver their first frame.
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut ready = false;
    while Instant::now() < deadline {
        if let Ok(status) = status_rx.recv_timeout(Duration::from_millis(150)) {
            if status.session_id != session {
                continue;
            }
            if status.phase == sonder_core::engine::EnginePhase::Error {
                panic!("capture failed: {:?}", status.message);
            }
            if status.screen_ready && status.camera_ready {
                ready = true;
                break;
            }
            if let Some(message) = status.message {
                eprintln!("capture note while waiting: {message}");
            }
        }
    }
    if !ready {
        panic!("real screen/camera did not both become ready within 25 seconds");
    }
    // Let capture slots settle briefly before timing the recording.
    std::thread::sleep(Duration::from_millis(500));

    let wall_started = Instant::now();
    let recording = recorder.begin_recording(&session).unwrap();
    std::thread::sleep(Duration::from_secs(8));
    let finished = recorder.stop_recording(&session).unwrap();
    let wall_ms = wall_started.elapsed().as_millis() as i64;

    let last_status = status_rx.try_iter().max_by_key(|snapshot| snapshot.frames);
    if let Some(snapshot) = &last_status {
        let total = (snapshot.fresh_frames + snapshot.repeated_frames).max(1);
        eprintln!(
            "real probe: frames={} fresh={} repeated={} repeated_ratio={:.1}%",
            snapshot.frames,
            snapshot.fresh_frames,
            snapshot.repeated_frames,
            snapshot.repeated_frames as f64 / total as f64 * 100.0
        );
    }
    let video = recorder
        .library()
        .recording_dir(&recording.id)
        .join("video.mp4");
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            video.to_str().unwrap(),
        ])
        .output()
        .expect("run ffprobe");
    let file_ms = (String::from_utf8_lossy(&probe.stdout)
        .trim()
        .parse::<f64>()
        .unwrap_or(0.0)
        * 1000.0) as i64;
    eprintln!(
        "real probe: wall={} ms service_duration={} ms container={} ms status={:?}",
        wall_ms, finished.duration_ms, file_ms, finished.status
    );
    assert_eq!(finished.status, RecordingStatus::Ready);
    let ratio = file_ms as f64 / wall_ms as f64;
    assert!(
        (0.80..=1.08).contains(&ratio),
        "real capture should stay near wall time, got {:.2}x",
        ratio
    );
}
