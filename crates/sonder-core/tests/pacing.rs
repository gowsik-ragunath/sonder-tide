//! Manual real-time pacing probe, not part of the default test suite.
//!
//! The encoded duration must track wall-clock time at the default quality.
//! A slow encoder/compositor must not turn a real-time recording into a
//! fast-forward clip. Run with:
//!   cargo test -p sonder-core --test pacing -- --ignored --nocapture

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sonder_core::config::{PipCorner, Quality, RecordingConfig, Resolution};
use sonder_core::engine::EngineManager;
use sonder_core::library::{Library, RecordingStatus};
use sonder_core::media::ToolPaths;
use sonder_core::service::Recorder;

fn config() -> RecordingConfig {
    RecordingConfig {
        use_demo: true,
        screen_source: Some("display".into()),
        camera_source: Some("demo".into()),
        microphone_source: Some("0".into()),
        resolution: Resolution::P1080,
        quality: Quality::Balanced,
        pip_corner: PipCorner::BottomRight,
        detection: false,
        transcription_language: None,
        screen_capture_mode: Default::default(),
    }
}

#[test]
#[ignore = "manual real-time pacing probe; records 1080p for 3 seconds"]
fn default_1080p_recording_keeps_wall_clock_duration() {
    let temp = tempfile::tempdir().unwrap();
    let library = Library::open(temp.path()).unwrap();
    let (status_tx, status_rx) = mpsc::channel();
    let (preview_tx, preview_rx) = mpsc::channel();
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
    let session = recorder.prepare_preview(config()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(frame) = preview_rx.recv_timeout(Duration::from_millis(100)) {
            if frame.session_id == session {
                break;
            }
        }
    }
    // Give the demo camera source a moment to publish its first frame so the
    // engine's wait-for-ready check passes immediately.
    std::thread::sleep(Duration::from_millis(350));

    recorder.begin_recording(&session).unwrap();
    // Wall time starts when the encoder starts, matching the UI timer. The
    // begin call includes one-time FFmpeg startup and hardware encoder probing.
    let wall_start = Instant::now();
    std::thread::sleep(Duration::from_millis(3000));
    let finished = recorder.stop_recording(&session).unwrap();
    let wall_ms = wall_start.elapsed().as_millis() as i64;
    assert_eq!(finished.status, RecordingStatus::Ready);
    let video = recorder
        .library()
        .recording_dir(&finished.id)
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
    let file_seconds: f64 = String::from_utf8_lossy(&probe.stdout)
        .trim()
        .parse()
        .expect("parse container duration");
    let file_ms = (file_seconds * 1000.0) as i64;
    let last_status = status_rx.try_iter().max_by_key(|snapshot| snapshot.frames);
    if let Some(snapshot) = &last_status {
        let repeats = snapshot.repeated_frames;
        let fresh = snapshot.fresh_frames;
        let total = (fresh + repeats).max(1);
        eprintln!(
            "fresh={} repeated={} repeated_ratio={:.1}%",
            fresh,
            repeats,
            repeats as f64 / total as f64 * 100.0
        );
        assert!(
            fresh > 0,
            "the engine must produce at least one fresh frame"
        );
    }
    let ratio = file_ms as f64 / wall_ms as f64;
    eprintln!(
        "wall={} ms, service-duration={} ms, container={} ms, ratio={:.2}",
        wall_ms, finished.duration_ms, file_ms, ratio
    );
    assert!(
        (0.85..=1.06).contains(&ratio),
        "media duration should track wall time, got {:.2}x (wall {} ms, container {} ms)",
        ratio,
        wall_ms,
        file_ms
    );
    assert!(
        (file_ms - finished.duration_ms).abs() <= 200,
        "container duration {} ms should match service duration {} ms",
        file_ms,
        finished.duration_ms
    );
}
