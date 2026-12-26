//! SQLite-backed recording library.
//!
//! Media lives in `<data_root>/recordings/<id>/`; the database at
//! `<data_root>/library.db` is the index the UI reads. All updates are
//! synchronous and short, so callers can use this from blocking worker threads.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use chrono::{Local, SecondsFormat, Utc};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::RecordingConfig;

pub const VIDEO_FILE: &str = "video.mp4";
pub const PART_FILE: &str = "recording.part.mp4";
pub const CAPTIONED_FILE: &str = "video.captioned.mp4";
pub const POSTER_FILE: &str = "poster.jpg";
pub const CAPTIONS_FILE: &str = "captions.vtt";
pub const TRANSCRIPT_FILE: &str = "transcript.json";
pub const DETECTIONS_FILE: &str = "detections.jsonl";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecordingStatus {
    Recording,
    Finalizing,
    Ready,
    Error,
}

impl RecordingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RecordingStatus::Recording => "recording",
            RecordingStatus::Finalizing => "finalizing",
            RecordingStatus::Ready => "ready",
            RecordingStatus::Error => "error",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "recording" => RecordingStatus::Recording,
            "finalizing" => RecordingStatus::Finalizing,
            "ready" => RecordingStatus::Ready,
            _ => RecordingStatus::Error,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TranscriptStatus {
    Pending,
    Running,
    Ready,
    Error,
    Skipped,
}

impl TranscriptStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TranscriptStatus::Pending => "pending",
            TranscriptStatus::Running => "running",
            TranscriptStatus::Ready => "ready",
            TranscriptStatus::Error => "error",
            TranscriptStatus::Skipped => "skipped",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "pending" => TranscriptStatus::Pending,
            "running" => TranscriptStatus::Running,
            "ready" => TranscriptStatus::Ready,
            "error" => TranscriptStatus::Error,
            _ => TranscriptStatus::Skipped,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub duration_ms: i64,
    pub width: i64,
    pub height: i64,
    pub fps: i64,
    pub has_microphone: bool,
    pub used_demo: bool,
    pub status: RecordingStatus,
    pub transcript_status: TranscriptStatus,
    pub error: Option<String>,
    pub transcript_error: Option<String>,
    pub has_video: bool,
    pub has_captioned: bool,
    pub has_poster: bool,
    pub has_captions: bool,
    pub has_transcript: bool,
}

const SELECT_COLUMNS: &str = "
    id, title, created_at, updated_at, duration_ms, width, height, fps,
    has_microphone, used_demo, status, transcript_status, error, transcript_error,
    video_file, captioned_file, poster_file, captions_file, transcript_file
";

pub struct Library {
    conn: Mutex<Connection>,
    data_root: PathBuf,
    recordings_dir: PathBuf,
}

impl Library {
    pub fn open(data_root: impl AsRef<Path>) -> Result<Self> {
        let data_root = data_root.as_ref().to_path_buf();
        let recordings_dir = data_root.join("recordings");
        fs::create_dir_all(&recordings_dir)
            .with_context(|| format!("create recordings directory {}", recordings_dir.display()))?;
        let db_path = data_root.join("library.db");
        let conn = Connection::open(&db_path)
            .with_context(|| format!("open library database {}", db_path.display()))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS recordings (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                fps INTEGER NOT NULL,
                has_microphone INTEGER NOT NULL DEFAULT 0,
                used_demo INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                transcript_status TEXT NOT NULL DEFAULT 'pending',
                error TEXT,
                transcript_error TEXT,
                video_file TEXT,
                captioned_file TEXT,
                poster_file TEXT,
                captions_file TEXT,
                transcript_file TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_recordings_created ON recordings(created_at DESC);
            ",
        )
        .context("initialize library schema")?;

        Ok(Self {
            conn: Mutex::new(conn),
            data_root,
            recordings_dir,
        })
    }

    pub fn data_root(&self) -> &Path {
        &self.data_root
    }

    pub fn recordings_dir(&self) -> &Path {
        &self.recordings_dir
    }

    pub fn recording_dir(&self, id: &str) -> PathBuf {
        self.recordings_dir.join(id)
    }

    pub fn create_recording(
        &self,
        config: &RecordingConfig,
        title: Option<&str>,
    ) -> Result<Recording> {
        let id = Uuid::new_v4().simple().to_string();
        let now = timestamp();
        let title = match title.map(str::trim).filter(|t| !t.is_empty()) {
            Some(title) => title.chars().take(160).collect::<String>(),
            None => default_title(),
        };
        let (width, height) = config.resolution.dimensions();
        let dir = self.recording_dir(&id);
        fs::create_dir_all(&dir)
            .with_context(|| format!("create recording directory {}", dir.display()))?;

        let conn = self.conn.lock();
        let insert = conn.execute(
            "INSERT INTO recordings (
                id, title, created_at, updated_at, width, height, fps,
                has_microphone, used_demo, status, transcript_status
             ) VALUES (?1, ?2, ?3, ?3, ?4, ?5, 30, ?6, ?7, 'recording', 'pending')",
            params![
                id,
                title,
                now,
                width as i64,
                height as i64,
                config.has_microphone() as i64,
                config.use_demo as i64,
            ],
        );
        if let Err(error) = insert {
            drop(conn);
            let _ = fs::remove_dir_all(&dir);
            return Err(error).context("insert recording row");
        }
        drop(conn);
        self.get(&id)
    }

    pub fn get(&self, id: &str) -> Result<Recording> {
        let conn = self.conn.lock();
        let sql = format!("SELECT {SELECT_COLUMNS} FROM recordings WHERE id = ?1");
        conn.query_row(&sql, params![id], row_to_recording)
            .optional()
            .context("query recording")?
            .ok_or_else(|| anyhow!("Recording not found: {id}"))
    }

    pub fn list(&self) -> Result<Vec<Recording>> {
        let conn = self.conn.lock();
        let sql =
            format!("SELECT {SELECT_COLUMNS} FROM recordings ORDER BY created_at DESC, id DESC");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_recording)?;
        let mut recordings = Vec::new();
        for row in rows {
            recordings.push(row?);
        }
        Ok(recordings)
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<Recording> {
        let title = title.trim();
        if title.is_empty() {
            return Err(anyhow!("A recording title cannot be empty."));
        }
        let title: String = title.chars().take(160).collect();
        {
            let conn = self.conn.lock();
            let changed = conn.execute(
                "UPDATE recordings SET title = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, title, timestamp()],
            )?;
            if changed == 0 {
                return Err(anyhow!("Recording not found: {id}"));
            }
        }
        self.get(id)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        // Fetch first so arbitrary ids cannot be used as filesystem paths.
        let _ = self.get(id)?;
        let dir = self.recording_dir(id);
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .with_context(|| format!("remove recording folder {}", dir.display()))?;
        }
        let conn = self.conn.lock();
        conn.execute("DELETE FROM recordings WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn mark_finalizing(&self, id: &str) -> Result<()> {
        self.simple_update(id, "status = 'finalizing', error = NULL, updated_at = ?2")
    }

    pub fn mark_error(&self, id: &str, error: &str) -> Result<()> {
        let clean: String = error.chars().take(500).collect();
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE recordings SET status = 'error', error = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, clean, timestamp()],
        )?;
        Ok(())
    }

    pub fn mark_video_ready(
        &self,
        id: &str,
        duration_ms: i64,
        width: i64,
        height: i64,
        fps: i64,
        poster_file: Option<&str>,
    ) -> Result<Recording> {
        {
            let conn = self.conn.lock();
            let has_mic: i64 = conn
                .query_row(
                    "SELECT has_microphone FROM recordings WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| anyhow!("Recording not found: {id}"))?;
            let transcript_status = if has_mic != 0 { "pending" } else { "skipped" };
            conn.execute(
                "UPDATE recordings SET
                    status = 'ready',
                    error = NULL,
                    transcript_error = NULL,
                    transcript_status = ?2,
                    duration_ms = ?3,
                    width = ?4,
                    height = ?5,
                    fps = ?6,
                    video_file = ?7,
                    poster_file = ?8,
                    updated_at = ?9
                 WHERE id = ?1",
                params![
                    id,
                    transcript_status,
                    duration_ms.max(0),
                    width,
                    height,
                    fps,
                    VIDEO_FILE,
                    poster_file,
                    timestamp()
                ],
            )?;
        }
        self.get(id)
    }

    /// Mark a ready recording as having a generated poster without changing
    /// its transcript state.
    pub fn set_poster_file(&self, id: &str, poster_file: &str) -> Result<Recording> {
        {
            let conn = self.conn.lock();
            let changed = conn.execute(
                "UPDATE recordings SET poster_file = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, poster_file, timestamp()],
            )?;
            if changed == 0 {
                return Err(anyhow!("Recording not found: {id}"));
            }
        }
        self.get(id)
    }

    pub fn set_transcript_running(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE recordings SET transcript_status = 'running', transcript_error = NULL, updated_at = ?2 WHERE id = ?1",
            params![id, timestamp()],
        )?;
        Ok(())
    }

    pub fn set_transcript_ready(
        &self,
        id: &str,
        transcript_file: &str,
        captions_file: &str,
        captioned_file: Option<&str>,
    ) -> Result<Recording> {
        {
            let conn = self.conn.lock();
            conn.execute(
                "UPDATE recordings SET
                    transcript_status = 'ready',
                    transcript_error = NULL,
                    transcript_file = ?2,
                    captions_file = ?3,
                    captioned_file = ?4,
                    updated_at = ?5
                 WHERE id = ?1",
                params![
                    id,
                    transcript_file,
                    captions_file,
                    captioned_file,
                    timestamp()
                ],
            )?;
        }
        self.get(id)
    }

    pub fn set_transcript_error(&self, id: &str, error: &str) -> Result<()> {
        let clean: String = error.chars().take(500).collect();
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE recordings SET transcript_status = 'error', transcript_error = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, clean, timestamp()],
        )?;
        Ok(())
    }

    /// Rows that were mid-recording when the application last exited.
    pub fn unfinished(&self) -> Result<Vec<Recording>> {
        let conn = self.conn.lock();
        let sql = format!(
            "SELECT {SELECT_COLUMNS} FROM recordings WHERE status IN ('recording', 'finalizing') ORDER BY created_at ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_recording)?;
        let mut recordings = Vec::new();
        for row in rows {
            recordings.push(row?);
        }
        Ok(recordings)
    }

    fn simple_update(&self, id: &str, assignment: &str) -> Result<()> {
        let conn = self.conn.lock();
        let sql = format!("UPDATE recordings SET {assignment} WHERE id = ?1");
        let changed = conn.execute(&sql, params![id, timestamp()])?;
        if changed == 0 {
            return Err(anyhow!("Recording not found: {id}"));
        }
        Ok(())
    }
}

fn row_to_recording(row: &Row<'_>) -> rusqlite::Result<Recording> {
    let status: String = row.get(10)?;
    let transcript_status: String = row.get(11)?;
    let video_file: Option<String> = row.get(14)?;
    let captioned_file: Option<String> = row.get(15)?;
    let poster_file: Option<String> = row.get(16)?;
    let captions_file: Option<String> = row.get(17)?;
    let transcript_file: Option<String> = row.get(18)?;

    Ok(Recording {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
        duration_ms: row.get(4)?,
        width: row.get(5)?,
        height: row.get(6)?,
        fps: row.get(7)?,
        has_microphone: row.get::<_, i64>(8)? != 0,
        used_demo: row.get::<_, i64>(9)? != 0,
        status: RecordingStatus::parse(&status),
        transcript_status: TranscriptStatus::parse(&transcript_status),
        error: row.get(12)?,
        transcript_error: row.get(13)?,
        has_video: video_file.is_some(),
        has_captioned: captioned_file.is_some(),
        has_poster: poster_file.is_some(),
        has_captions: captions_file.is_some(),
        has_transcript: transcript_file.is_some(),
    })
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn default_title() -> String {
    format!("Recording · {}", Local::now().format("%b %-d, %H:%M"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> RecordingConfig {
        RecordingConfig {
            use_demo: true,
            screen_source: Some("display".into()),
            camera_source: None,
            microphone_source: Some("0".into()),
            ..RecordingConfig::default()
        }
    }

    #[test]
    fn create_list_rename_and_delete() {
        let temp = tempfile::tempdir().unwrap();
        let library = Library::open(temp.path()).unwrap();
        let created = library.create_recording(&test_config(), None).unwrap();
        assert_eq!(created.status, RecordingStatus::Recording);
        assert_eq!(created.transcript_status, TranscriptStatus::Pending);
        assert!(created.has_microphone);
        assert!(library.recording_dir(&created.id).is_dir());

        let renamed = library.rename(&created.id, "  Launch notes  ").unwrap();
        assert_eq!(renamed.title, "Launch notes");
        assert_eq!(library.list().unwrap().len(), 1);

        library
            .mark_video_ready(&created.id, 4200, 1920, 1080, 30, Some(POSTER_FILE))
            .unwrap();
        library
            .set_transcript_ready(
                &created.id,
                TRANSCRIPT_FILE,
                CAPTIONS_FILE,
                Some(CAPTIONED_FILE),
            )
            .unwrap();
        let ready = library.get(&created.id).unwrap();
        assert_eq!(ready.status, RecordingStatus::Ready);
        assert_eq!(ready.transcript_status, TranscriptStatus::Ready);
        assert_eq!(ready.duration_ms, 4200);
        assert!(ready.has_video && ready.has_poster && ready.has_transcript && ready.has_captioned);
        assert!(ready.has_captions);

        library.delete(&created.id).unwrap();
        assert!(!library.recording_dir(&created.id).exists());
        assert!(library.get(&created.id).is_err());
        assert!(library.list().unwrap().is_empty());
    }

    #[test]
    fn recording_without_microphone_skips_transcription() {
        let temp = tempfile::tempdir().unwrap();
        let library = Library::open(temp.path()).unwrap();
        let mut config = test_config();
        config.microphone_source = None;
        let created = library.create_recording(&config, Some("Silent")).unwrap();
        let ready = library
            .mark_video_ready(&created.id, 1000, 1280, 720, 30, None)
            .unwrap();
        assert_eq!(ready.transcript_status, TranscriptStatus::Skipped);
    }

    #[test]
    fn unfinished_returns_only_in_progress_rows() {
        let temp = tempfile::tempdir().unwrap();
        let library = Library::open(temp.path()).unwrap();
        let first = library
            .create_recording(&test_config(), Some("One"))
            .unwrap();
        let second = library
            .create_recording(&test_config(), Some("Two"))
            .unwrap();
        library
            .mark_video_ready(&second.id, 1000, 1280, 720, 30, None)
            .unwrap();
        let rows = library.unfinished().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, first.id);
    }

    #[test]
    fn delete_rejects_unknown_ids_without_touching_paths() {
        let temp = tempfile::tempdir().unwrap();
        let library = Library::open(temp.path()).unwrap();
        assert!(library.delete("../library.db").is_err());
        assert!(library.data_root().join("library.db").exists());
    }
}
