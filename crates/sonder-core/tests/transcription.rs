//! Real transcription pass through whisper.cpp when the local tool pack exists.
//!
//! The audio fixture is the public-domain John F. Kennedy "ask not" excerpt
//! distributed with whisper.cpp samples. Synthetic microphone tones are replaced
//! with this speech track so the test covers the same path as a spoken take.

use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sonder_core::config::{PipCorner, Quality, RecordingConfig, Resolution};
use sonder_core::engine::EngineManager;
use sonder_core::library::{
    Library, RecordingStatus, TranscriptStatus, CAPTIONED_FILE, CAPTIONS_FILE, TRANSCRIPT_FILE,
    VIDEO_FILE,
};
use sonder_core::media::ToolPaths;
use sonder_core::service::Recorder;

fn demo_config() -> RecordingConfig {
    RecordingConfig {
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
    }
}

#[test]
#[ignore = "manual transcription integration; requires whisper.cpp and a model"]
fn real_speech_is_transcribed_and_soft_muxed_when_whisper_is_installed() {
    let temp = tempfile::tempdir().unwrap();
    let tools = ToolPaths::discover(temp.path(), &[]);
    if !tools.transcription_ready() {
        eprintln!(
            "skipping real transcription test: run scripts/setup-whisper.sh to install whisper.cpp and a model"
        );
        return;
    }

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/jfk.wav");
    assert!(fixture.is_file(), "missing fixture {}", fixture.display());

    let library = Library::open(temp.path()).unwrap();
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
    let recorder = Recorder::new(library, engine, tools.clone());

    // Produce a genuine ready recording through the engine first.
    let session_id = recorder.prepare_preview(demo_config()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut saw_preview = false;
    while Instant::now() < deadline && !saw_preview {
        if let Ok(frame) = preview_rx.recv_timeout(Duration::from_millis(100)) {
            saw_preview = frame.session_id == session_id;
        }
    }
    assert!(saw_preview, "demo preview never arrived");
    recorder.begin_recording(&session_id).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    let finished = recorder.stop_recording(&session_id).unwrap();
    assert_eq!(finished.status, RecordingStatus::Ready);
    assert_eq!(finished.transcript_status, TranscriptStatus::Pending);

    // Swap the audio track for speech, keeping the real encoded video stream.
    let dir = recorder.library().recording_dir(&finished.id);
    let video = dir.join(VIDEO_FILE);
    let swapped = dir.join("video.with-speech.mp4");
    let swap = Command::new(&tools.ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-i",
            video.to_str().unwrap(),
            "-i",
            fixture.to_str().unwrap(),
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-movflags",
            "+faststart",
            swapped.to_str().unwrap(),
        ])
        .output()
        .expect("run ffmpeg to swap speech audio");
    assert!(
        swap.status.success(),
        "ffmpeg audio swap failed: {}",
        String::from_utf8_lossy(&swap.stderr)
    );
    std::fs::rename(&swapped, &video).unwrap();

    let done = recorder
        .transcribe_recording(&finished.id, Some("en"))
        .expect("transcription should succeed with tools installed");
    assert_eq!(done.transcript_status, TranscriptStatus::Ready);
    assert!(done.transcript_error.is_none());
    assert!(done.has_transcript && done.has_captions && done.has_captioned);

    let transcript = recorder
        .read_transcript(&finished.id)
        .unwrap()
        .expect("transcript json");
    let lower = transcript.text.to_lowercase();
    assert!(
        lower.contains("ask not") && lower.contains("country"),
        "unexpected transcript: {}",
        transcript.text
    );
    assert!(!transcript.segments.is_empty());
    assert!(transcript.segments.iter().all(|s| s.end_ms > s.start_ms));

    let vtt = std::fs::read_to_string(dir.join(CAPTIONS_FILE)).unwrap();
    assert!(vtt.starts_with("WEBVTT"));
    assert!(vtt.to_lowercase().contains("ask not"));
    assert!(dir.join(TRANSCRIPT_FILE).is_file());
    assert!(dir.join(CAPTIONED_FILE).is_file());
    assert!(!dir.join("audio.16k.wav").exists());

    // The captioned copy must contain a subtitle stream alongside video and audio.
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name",
            "-of",
            "csv=p=0",
            dir.join(CAPTIONED_FILE).to_str().unwrap(),
        ])
        .output()
        .expect("run ffprobe on captioned copy");
    let streams = String::from_utf8_lossy(&probe.stdout);
    assert!(streams.contains("h264,video"), "{streams}");
    assert!(streams.contains("aac,audio"), "{streams}");
    assert!(streams.contains("mov_text,subtitle"), "{streams}");

    // A second call is a valid retry and replaces outputs idempotently.
    let again = recorder.transcribe_recording(&finished.id, None).unwrap();
    assert_eq!(again.transcript_status, TranscriptStatus::Ready);
}
