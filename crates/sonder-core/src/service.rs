//! High-level recorder operations: preview, record, finalize, transcribe,
//! recover. The Tauri layer calls into this type; it never manipulates files
//! or FFmpeg directly.

use std::fs;
use std::process::{Command, Stdio};

use anyhow::{anyhow, bail, Context, Result};

use crate::config::RecordingConfig;
use crate::encode;
use crate::engine::{CaptureOutcome, EngineManager};
use crate::library::{
    Library, Recording, RecordingStatus, CAPTIONED_FILE, CAPTIONS_FILE, DETECTIONS_FILE, PART_FILE,
    POSTER_FILE, TRANSCRIPT_FILE, VIDEO_FILE,
};
use crate::media::ToolPaths;
use crate::transcript::{self, Transcript};

pub struct Recorder {
    library: Library,
    engine: EngineManager,
    tools: ToolPaths,
}

impl Recorder {
    pub fn new(library: Library, engine: EngineManager, tools: ToolPaths) -> Self {
        Self {
            library,
            engine,
            tools,
        }
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn tools(&self) -> &ToolPaths {
        &self.tools
    }

    pub fn engine(&self) -> &EngineManager {
        &self.engine
    }

    pub fn prepare_preview(&self, config: RecordingConfig) -> Result<String> {
        self.engine.prepare_preview(config)
    }

    pub fn cancel_preview(&self, session_id: &str) -> Result<()> {
        self.engine.cancel_preview(session_id)
    }

    pub fn begin_recording(&self, session_id: &str) -> Result<Recording> {
        let config = self
            .engine
            .session_config(session_id)
            .ok_or_else(|| anyhow!("The preview session is no longer active."))?;
        let recording = self.library.create_recording(&config, None)?;
        let part_path = self.library.recording_dir(&recording.id).join(PART_FILE);
        if let Err(error) = self
            .engine
            .begin_recording(session_id, &recording.id, &part_path)
        {
            let _ = self.library.mark_error(&recording.id, &error.to_string());
            return Err(error);
        }
        self.library.get(&recording.id)
    }

    /// Stop the engine, remux the fragmented file into `video.mp4`, extract a
    /// poster, and update the library row. Transcription is scheduled by the
    /// caller after this returns so preview becomes available immediately.
    pub fn stop_recording(&self, session_id: &str) -> Result<Recording> {
        let outcome = self.engine.stop_recording(session_id)?;
        let _ = self.library.mark_finalizing(&outcome.recording_id);
        self.finalize_outcome(outcome)
    }

    fn finalize_outcome(&self, outcome: CaptureOutcome) -> Result<Recording> {
        let dir = self.library.recording_dir(&outcome.recording_id);
        let final_path = dir.join(VIDEO_FILE);
        let poster_path = dir.join(POSTER_FILE);

        if let Err(error) =
            encode::remux_faststart(&self.tools.ffmpeg, &outcome.part_path, &final_path)
        {
            let message = format!("The recording could not be finalized: {error}");
            let _ = self.library.mark_error(&outcome.recording_id, &message);
            return Err(anyhow!(message));
        }
        if !final_path.is_file() || fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0) == 0 {
            let message = "The recording finished without producing a playable video.";
            let _ = self.library.mark_error(&outcome.recording_id, message);
            bail!(message);
        }

        // The video is playable as soon as the stream-copy remux completes.
        // Poster extraction and transcription run afterward in the background
        // worker so the preview page opens immediately.
        let recording = self.library.mark_video_ready(
            &outcome.recording_id,
            outcome.duration_ms as i64,
            outcome.width as i64,
            outcome.height as i64,
            outcome.fps as i64,
            None,
        )?;

        // The finalized video supersedes the crash-recovery fragments.
        let _ = fs::remove_file(&outcome.part_path);
        let _ = fs::remove_file(dir.join("recording.part.ffmpeg.log"));
        let _ = poster_path;
        Ok(recording)
    }

    /// Generate and record a poster for an already-finalized recording. The
    /// video is left untouched, so this is safe to run in the background after
    /// the preview page has opened.
    pub fn ensure_poster(&self, id: &str) -> Result<Option<Recording>> {
        let recording = self.library.get(id)?;
        if recording.has_poster {
            return Ok(None);
        }
        let dir = self.library.recording_dir(id);
        let video = dir.join(VIDEO_FILE);
        if !video.is_file() {
            bail!("The recording video is not ready yet.");
        }
        let poster = dir.join(POSTER_FILE);
        encode::extract_poster(&self.tools.ffmpeg, &video, &poster)?;
        if !poster.is_file() {
            bail!("Poster extraction did not produce a file.");
        }
        self.library.set_poster_file(id, POSTER_FILE).map(Some)
    }

    pub fn list_recordings(&self) -> Result<Vec<Recording>> {
        self.library.list()
    }

    pub fn get_recording(&self, id: &str) -> Result<Recording> {
        self.library.get(id)
    }

    pub fn rename_recording(&self, id: &str, title: &str) -> Result<Recording> {
        self.library.rename(id, title)
    }

    pub fn delete_recording(&self, id: &str) -> Result<()> {
        let recording = self.library.get(id)?;
        if recording.status == RecordingStatus::Recording {
            bail!("Stop the recording before deleting it.");
        }
        self.library.delete(id)
    }

    /// Open the recording's folder in the system file manager. On Windows and
    /// macOS the finished video is selected when it exists; on Linux the
    /// folder is opened with xdg-open. The folder is resolved from the library
    /// row, never from a caller-supplied path.
    pub fn reveal_recording(&self, id: &str) -> Result<()> {
        let _ = self.library.get(id)?;
        let dir = self.library.recording_dir(id);
        if !dir.is_dir() {
            bail!("The recording folder no longer exists.");
        }
        let video = dir.join(VIDEO_FILE);
        let select_target = video.is_file().then_some(video);

        #[cfg(target_os = "linux")]
        {
            let _ = &select_target;
            Command::new("xdg-open")
                .arg(&dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("open the system file manager")?;
        }

        #[cfg(target_os = "macos")]
        {
            let target = select_target.as_ref().unwrap_or(&dir);
            Command::new("open")
                .arg("-R")
                .arg(target)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("open Finder")?;
        }

        #[cfg(target_os = "windows")]
        {
            let mut command = Command::new("explorer");
            if let Some(target) = &select_target {
                command.arg(format!("/select,{}", target.display()));
            } else {
                command.arg(&dir);
            }
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("open File Explorer")?;
        }

        Ok(())
    }

    /// Final-only transcription. Safe to call again as a retry. The returned
    /// error is also persisted on the recording row so the UI can explain it.
    pub fn transcribe_recording(&self, id: &str, language: Option<&str>) -> Result<Recording> {
        let recording = self.library.get(id)?;
        if !recording.has_video {
            bail!("The recording does not have a video to transcribe yet.");
        }
        if !recording.has_microphone {
            return self.library.get(id);
        }

        self.library.set_transcript_running(id)?;
        let result = self.run_transcription(&recording, language);
        match result {
            Ok(recording) => Ok(recording),
            Err(error) => {
                let message = error.to_string();
                let _ = self.library.set_transcript_error(id, &message);
                Err(error)
            }
        }
    }

    fn run_transcription(
        &self,
        recording: &Recording,
        language: Option<&str>,
    ) -> Result<Recording> {
        if !self.tools.transcription_ready() {
            bail!(
                "Transcription tools are not installed yet. Run scripts/setup-whisper.sh, then retry transcription."
            );
        }
        let dir = self.library.recording_dir(&recording.id);
        let video = dir.join(VIDEO_FILE);
        let wav = dir.join("audio.16k.wav");
        let raw_prefix = dir.join("transcript.raw");

        let result = (|| -> Result<Recording> {
            encode::extract_transcription_audio(&self.tools.ffmpeg, &video, &wav)
                .context("prepare audio for transcription")?;
            let threads = (std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                / 2)
            .clamp(1, 4);
            // Explicit environment override wins, then the UI language choice.
            // "auto" or an empty value means whisper should detect the language.
            let env_language = std::env::var("SONDER_WHISPER_LANGUAGE")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("auto"));
            let requested = env_language.or_else(|| {
                language
                    .map(str::trim)
                    .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("auto"))
                    .map(str::to_string)
            });
            let transcript = transcript::run_whisper(
                &self.tools,
                &wav,
                &raw_prefix,
                requested.as_deref(),
                threads,
            )?;

            let transcript_path = dir.join(TRANSCRIPT_FILE);
            fs::write(
                &transcript_path,
                serde_json::to_vec_pretty(&transcript).context("serialize transcript")?,
            )
            .with_context(|| format!("write {}", transcript_path.display()))?;

            let vtt_path = dir.join(CAPTIONS_FILE);
            fs::write(&vtt_path, transcript::transcript_to_vtt(&transcript))
                .with_context(|| format!("write {}", vtt_path.display()))?;

            let captioned_path = dir.join(CAPTIONED_FILE);
            let captioned_file = match encode::attach_subtitles(
                &self.tools.ffmpeg,
                &video,
                &vtt_path,
                &captioned_path,
            ) {
                Ok(()) if captioned_path.is_file() => Some(CAPTIONED_FILE),
                _ => None,
            };

            self.library.set_transcript_ready(
                &recording.id,
                TRANSCRIPT_FILE,
                CAPTIONS_FILE,
                captioned_file,
            )
        })();

        let _ = fs::remove_file(&wav);
        let _ = fs::remove_file(dir.join("transcript.raw.json"));
        result
    }

    pub fn read_transcript(&self, id: &str) -> Result<Option<Transcript>> {
        let recording = self.library.get(id)?;
        if !recording.has_transcript {
            return Ok(None);
        }
        let path = self.library.recording_dir(id).join(TRANSCRIPT_FILE);
        if !path.is_file() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let transcript: Transcript = serde_json::from_str(&raw).context("parse transcript.json")?;
        Ok(Some(transcript))
    }

    /// Recover recordings that were active when the app last exited. Remuxing a
    /// fragmented MP4 salvages every flushed fragment; anything unsalvageable
    /// is marked failed with a clear message instead of disappearing.
    pub fn recover_interrupted(&self) -> Result<Vec<Recording>> {
        let mut recovered = Vec::new();
        for recording in self.library.unfinished()? {
            let dir = self.library.recording_dir(&recording.id);
            let part = dir.join(PART_FILE);
            let video = dir.join(VIDEO_FILE);
            let poster = dir.join(POSTER_FILE);

            let finished = if part.is_file() {
                match encode::remux_faststart(&self.tools.ffmpeg, &part, &video) {
                    Ok(()) if video.is_file() => {
                        let poster_file =
                            match encode::extract_poster(&self.tools.ffmpeg, &video, &poster) {
                                Ok(()) if poster.is_file() => Some(POSTER_FILE),
                                _ => None,
                            };
                        let _ = fs::remove_file(&part);
                        let _ = fs::remove_file(dir.join("recording.part.ffmpeg.log"));
                        self.library
                            .mark_video_ready(
                                &recording.id,
                                recording.duration_ms.max(0),
                                recording.width,
                                recording.height,
                                recording.fps,
                                poster_file,
                            )
                            .ok()
                    }
                    Ok(()) => None,
                    Err(_) => None,
                }
            } else if video.is_file() {
                let poster_file = poster.is_file().then_some(POSTER_FILE);
                self.library
                    .mark_video_ready(
                        &recording.id,
                        recording.duration_ms.max(0),
                        recording.width,
                        recording.height,
                        recording.fps,
                        poster_file,
                    )
                    .ok()
            } else {
                None
            };

            match finished {
                Some(updated) => recovered.push(updated),
                None => {
                    let _ = self.library.mark_error(
                        &recording.id,
                        "Sonder Tide closed before this recording could be finalized.",
                    );
                }
            }
        }
        Ok(recovered)
    }

    /// Resolve an asset in a recording folder, enforcing the whitelist. Used
    /// by the media server and useful for tests.
    pub fn asset_path(&self, id: &str, asset: &str) -> Option<std::path::PathBuf> {
        let allowed = matches!(
            asset,
            VIDEO_FILE
                | CAPTIONED_FILE
                | POSTER_FILE
                | CAPTIONS_FILE
                | TRANSCRIPT_FILE
                | DETECTIONS_FILE
        );
        if !allowed {
            return None;
        }
        let _ = self.library.get(id).ok()?;
        let path = self.library.recording_dir(id).join(asset);
        path.is_file().then_some(path)
    }
}
