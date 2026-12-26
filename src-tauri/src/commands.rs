//! Thin Tauri command boundary. All real work happens in `sonder-core`;
//! commands only translate values, emit UI events, and schedule background
//! transcription jobs.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use sonder_core::capture::{list_devices, DeviceLists};
use sonder_core::config::RecordingConfig;
use sonder_core::library::{Recording, TranscriptStatus};
use sonder_core::transcript::Transcript;

use crate::state::{AppState, TranscriptionJob};

type CommandResult<T> = Result<T, String>;

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInfo {
    pub session_id: String,
    pub preview_url: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingDetail {
    pub recording: Recording,
    pub transcript: Option<Transcript>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub data_dir: String,
    pub whisper_bin_found: bool,
    pub whisper_model_found: bool,
    pub transcription_ready: bool,
    pub has_active_session: bool,
}

#[tauri::command]
pub fn get_devices() -> DeviceLists {
    list_devices()
}

#[tauri::command]
pub fn prepare_preview(
    state: State<'_, AppState>,
    config: RecordingConfig,
) -> CommandResult<PreviewInfo> {
    let session_id = state.recorder.prepare_preview(config).map_err(message)?;
    let preview_url = state.server.preview_url(&session_id);
    Ok(PreviewInfo {
        session_id,
        preview_url,
    })
}

#[tauri::command]
pub fn cancel_preview(state: State<'_, AppState>, session_id: String) -> CommandResult<()> {
    state.recorder.cancel_preview(&session_id).map_err(message)
}

#[tauri::command]
pub async fn begin_recording(app: AppHandle, session_id: String) -> CommandResult<Recording> {
    let state = app.state::<AppState>();
    let recorder = Arc::clone(&state.recorder);
    let recording =
        tauri::async_runtime::spawn_blocking(move || recorder.begin_recording(&session_id))
            .await
            .map_err(|error| format!("recording task failed: {error}"))?
            .map_err(message)?;
    let _ = app.emit(
        "library://changed",
        serde_json::json!({ "id": recording.id, "reason": "recording-started" }),
    );
    Ok(recording)
}

#[tauri::command]
pub async fn stop_recording(
    app: AppHandle,
    session_id: String,
    language: Option<String>,
) -> CommandResult<Recording> {
    let state = app.state::<AppState>();
    let recorder = Arc::clone(&state.recorder);
    let recording =
        tauri::async_runtime::spawn_blocking(move || recorder.stop_recording(&session_id))
            .await
            .map_err(|error| format!("stop task failed: {error}"))?
            .map_err(message)?;
    let _ = app.emit(
        "library://changed",
        serde_json::json!({ "id": recording.id, "reason": "recording-saved" }),
    );
    let should_transcribe = recording.status == sonder_core::library::RecordingStatus::Ready
        && recording.transcript_status == TranscriptStatus::Pending
        && recording.has_microphone;
    schedule_post_processing(app, recording.id.clone(), language, should_transcribe);
    Ok(recording)
}

#[tauri::command]
pub fn list_recordings(state: State<'_, AppState>) -> CommandResult<Vec<Recording>> {
    state.recorder.list_recordings().map_err(message)
}

#[tauri::command]
pub fn get_recording(state: State<'_, AppState>, id: String) -> CommandResult<RecordingDetail> {
    let recording = state.recorder.get_recording(&id).map_err(message)?;
    let transcript = state.recorder.read_transcript(&id).map_err(message)?;
    Ok(RecordingDetail {
        recording,
        transcript,
    })
}

#[tauri::command]
pub fn rename_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    title: String,
) -> CommandResult<Recording> {
    let recording = state
        .recorder
        .rename_recording(&id, &title)
        .map_err(message)?;
    let _ = app.emit(
        "library://changed",
        serde_json::json!({ "id": id, "reason": "renamed" }),
    );
    Ok(recording)
}

#[tauri::command]
pub async fn delete_recording(app: AppHandle, id: String) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let recorder = Arc::clone(&state.recorder);
    let id_for_task = id.clone();
    tauri::async_runtime::spawn_blocking(move || recorder.delete_recording(&id_for_task))
        .await
        .map_err(|error| format!("delete task failed: {error}"))?
        .map_err(message)?;
    let _ = app.emit(
        "library://changed",
        serde_json::json!({ "id": id, "reason": "deleted" }),
    );
    Ok(())
}

#[tauri::command]
pub fn reveal_recording(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    state.recorder.reveal_recording(&id).map_err(message)
}

#[tauri::command]
pub fn retry_transcription(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    language: Option<String>,
) -> CommandResult<()> {
    let recording = state.recorder.get_recording(&id).map_err(message)?;
    if !recording.has_video {
        return Err("This recording does not have a playable video yet.".into());
    }
    if !recording.has_microphone {
        return Err("This recording was made without a microphone.".into());
    }
    if state.transcribing.lock().contains(&id) {
        return Ok(());
    }
    schedule_transcription(app, id, language);
    Ok(())
}

#[tauri::command]
pub fn get_media_url(
    state: State<'_, AppState>,
    id: String,
    asset: String,
) -> CommandResult<String> {
    if state.recorder.asset_path(&id, &asset).is_none() {
        return Err("That media file is not available.".into());
    }
    Ok(state.server.media_url(&id, &asset))
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    let tools = state.recorder.tools();
    AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        platform: std::env::consts::OS.into(),
        data_dir: state
            .recorder
            .library()
            .data_root()
            .to_string_lossy()
            .to_string(),
        whisper_bin_found: tools.whisper_bin.is_some(),
        whisper_model_found: tools.whisper_model.is_some(),
        transcription_ready: tools.transcription_ready(),
        has_active_session: state.recorder.engine().current_session_id().is_some(),
    }
}

pub fn schedule_transcription(app: AppHandle, id: String, language: Option<String>) {
    schedule_post_processing(app, id, language, true);
}

/// Queue poster extraction and optional transcription behind the finalized
/// video. Transcription jobs are deduplicated per recording id.
pub fn schedule_post_processing(
    app: AppHandle,
    id: String,
    language: Option<String>,
    transcribe: bool,
) {
    let state = app.state::<AppState>();
    if transcribe {
        let mut guard = state.transcribing.lock();
        if !guard.insert(id.clone()) {
            return;
        }
    }
    let language = language
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("auto"));
    let job = TranscriptionJob {
        id: id.clone(),
        language,
        transcribe,
    };
    if state.transcription_tx.send(job).is_err() && transcribe {
        state.transcribing.lock().remove(&id);
    }
}
