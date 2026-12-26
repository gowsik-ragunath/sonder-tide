use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sonder_core::config::{PipCorner, Quality, RecordingConfig, Resolution};
use sonder_core::engine::EngineManager;
use sonder_core::library::{Library, RecordingStatus, TranscriptStatus};
use sonder_core::media::ToolPaths;
use sonder_core::service::Recorder;

#[test]
fn demo_recording_runs_through_preview_record_and_finalize() {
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

    let config = RecordingConfig {
        use_demo: true,
        screen_source: Some("display".into()),
        camera_source: None,
        microphone_source: Some("0".into()),
        resolution: Resolution::P720,
        quality: Quality::Compact,
        pip_corner: PipCorner::BottomRight,
        detection: false,
        transcription_language: None,
        screen_capture_mode: Default::default(),
    };

    let session_id = recorder.prepare_preview(config).unwrap();

    // Wait for a real preview JPEG. Receiving one means the compositor ran
    // and at least one video source is ready to record.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut got_preview = false;
    while Instant::now() < deadline && !got_preview {
        match preview_rx.recv_timeout(Duration::from_millis(100)) {
            Ok(frame) if frame.session_id == session_id => {
                assert_eq!(&frame.jpeg[..2], &[0xff, 0xd8]);
                got_preview = true;
            }
            Ok(_) => {}
            Err(_) => {}
        }
    }
    assert!(got_preview, "preview frames never arrived");

    let recording = recorder.begin_recording(&session_id).unwrap();
    assert_eq!(recording.status, RecordingStatus::Recording);
    assert!(recording.has_microphone);

    std::thread::sleep(Duration::from_millis(1600));

    let finished = recorder.stop_recording(&session_id).unwrap();
    assert_eq!(
        finished.status,
        RecordingStatus::Ready,
        "error: {:?}",
        finished.error
    );
    assert_eq!(finished.transcript_status, TranscriptStatus::Pending);
    assert!(finished.has_video);
    assert!(!finished.has_poster, "poster runs after video is ready");
    assert!(finished.has_microphone);
    assert!(
        (1200..=2200).contains(&finished.duration_ms),
        "unexpected duration {} ms",
        finished.duration_ms
    );

    let dir = recorder.library().recording_dir(&finished.id);
    let video = dir.join("video.mp4");
    assert!(video.is_file());
    assert!(std::fs::metadata(&video).unwrap().len() > 10_000);
    assert!(!dir.join("poster.jpg").exists());
    let poster = recorder
        .ensure_poster(&finished.id)
        .unwrap()
        .expect("poster record");
    assert!(poster.has_poster);
    assert!(dir.join("poster.jpg").is_file());
    assert!(!dir.join("recording.part.mp4").exists());

    // Status events should have progressed through preview and recording.
    let phases: Vec<String> = status_rx
        .try_iter()
        .map(|status| format!("{:?}", status.phase))
        .collect();
    assert!(phases.iter().any(|phase| phase == "Preview"), "{phases:?}");
    assert!(
        phases.iter().any(|phase| phase == "Recording"),
        "{phases:?}"
    );

    // The library row is what the library page reads.
    let recordings = recorder.list_recordings().unwrap();
    assert_eq!(recordings.len(), 1);
    assert_eq!(recordings[0].id, finished.id);

    recorder.delete_recording(&finished.id).unwrap();
    assert!(!dir.exists());
}
