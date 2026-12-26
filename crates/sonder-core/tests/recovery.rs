//! A recording interrupted before the service could finalize it must come back
//! as a playable take on the next startup.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use sonder_core::config::{PipCorner, Quality, RecordingConfig, Resolution};
use sonder_core::engine::EngineManager;
use sonder_core::library::{Library, RecordingStatus, PART_FILE, VIDEO_FILE};
use sonder_core::media::ToolPaths;
use sonder_core::service::Recorder;

fn config() -> RecordingConfig {
    RecordingConfig {
        use_demo: true,
        screen_source: Some("display".into()),
        camera_source: None,
        microphone_source: None,
        resolution: Resolution::P720,
        quality: Quality::Compact,
        pip_corner: PipCorner::BottomRight,
        detection: false,
        transcription_language: None,
        screen_capture_mode: Default::default(),
    }
}

fn tools() -> ToolPaths {
    ToolPaths {
        ffmpeg: std::env::var_os("SONDER_FFMPEG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffmpeg")),
        whisper_bin: None,
        whisper_model: None,
    }
}

#[test]
fn dropped_engine_leaves_a_part_file_that_startup_recovery_remuxes() {
    let temp = tempfile::tempdir().unwrap();
    let data_root = temp.path();

    let recording_id;
    {
        let library = Library::open(data_root).unwrap();
        let (status_tx, _status_rx) = mpsc::channel();
        let (preview_tx, preview_rx) = mpsc::channel();
        let engine = EngineManager::new(
            move |status| {
                let _ = status_tx.send(status);
            },
            move |frame| {
                let _ = preview_tx.send(frame);
            },
        );
        let recorder = Recorder::new(library, engine, tools());
        let session_id = recorder.prepare_preview(config()).unwrap();

        // Wait for the first preview frame so the demo screen slot is ready.
        let frame = preview_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("demo preview frame");
        assert_eq!(frame.session_id, session_id);

        let recording = recorder.begin_recording(&session_id).unwrap();
        recording_id = recording.id.clone();
        std::thread::sleep(Duration::from_millis(1300));
        // Dropping the Recorder signals the engine to stop. The session thread
        // finishes FFmpeg and leaves the fragmented part file behind, which is
        // the same on-disk state as a process that died before finalization.
        drop(recorder);
    }
    std::thread::sleep(Duration::from_millis(1200));

    let library = Library::open(data_root).unwrap();
    let row = library.get(&recording_id).unwrap();
    assert_eq!(row.status, RecordingStatus::Recording);
    let dir = library.recording_dir(&recording_id);
    assert!(dir.join(PART_FILE).is_file(), "part file should exist");
    assert!(!dir.join(VIDEO_FILE).exists());

    let engine = EngineManager::new(|_| {}, |_| {});
    let recovered_recorder = Recorder::new(library, engine, tools());
    let recovered = recovered_recorder.recover_interrupted().unwrap();
    assert_eq!(recovered.len(), 1);
    let recovered = &recovered[0];
    assert_eq!(recovered.id, recording_id);
    assert_eq!(recovered.status, RecordingStatus::Ready);
    assert!(recovered.has_video);
    assert_eq!(
        recovered.transcript_status,
        sonder_core::library::TranscriptStatus::Skipped
    );
    assert!(dir.join(VIDEO_FILE).is_file());
    assert!(dir.join("poster.jpg").is_file());
    assert!(!dir.join(PART_FILE).exists());
    assert!(recovered_recorder.get_recording(&recording_id).is_ok());
}
