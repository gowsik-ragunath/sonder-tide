//! Sonder Tide desktop shell.
//!
//! This crate is deliberately thin: Tauri commands translate requests into
//! `sonder-core` calls and the local media server transports bytes. Recording,
//! composition, encoding, storage, and transcription live in `sonder-core`.

mod commands;
mod server;
mod state;

use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use tauri::{Emitter, Manager};

use sonder_core::engine::EngineManager;
use sonder_core::library::Library;
use sonder_core::media::ToolPaths;
use sonder_core::service::Recorder;

use crate::state::AppState;

/// When running from an AppImage/AppDir, make sure WebKit's GStreamer child
/// processes use the bundled plugins and scanner. The generated AppRun script
/// can evaluate the GStreamer hook before APPDIR is exported, which otherwise
/// points at host plugins and makes startup scan mismatched libraries.
#[cfg(target_os = "linux")]
fn fix_appimage_gstreamer_env() {
    let Some(appdir) = std::env::var_os("APPDIR") else {
        return;
    };
    let root = std::path::PathBuf::from(appdir);
    let plugins = root.join("usr/lib/gstreamer-1.0");
    if !plugins.is_dir() {
        return;
    }
    std::env::set_var("GST_PLUGIN_SYSTEM_PATH", &plugins);
    std::env::set_var("GST_PLUGIN_SYSTEM_PATH_1_0", &plugins);
    std::env::set_var("GST_PLUGIN_PATH", &plugins);
    std::env::set_var("GST_PLUGIN_PATH_1_0", &plugins);
    for (key, rel) in [
        (
            "GST_PLUGIN_SCANNER_1_0",
            "usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner",
        ),
        (
            "GST_PTP_HELPER_1_0",
            "usr/lib/gstreamer1.0/gstreamer-1.0/gst-ptp-helper",
        ),
    ] {
        let path = root.join(rel);
        if path.is_file() {
            std::env::set_var(key, path);
        }
    }
}

pub fn run() {
    #[cfg(target_os = "linux")]
    fix_appimage_gstreamer_env();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_devices,
            commands::prepare_preview,
            commands::cancel_preview,
            commands::begin_recording,
            commands::stop_recording,
            commands::list_recordings,
            commands::get_recording,
            commands::rename_recording,
            commands::delete_recording,
            commands::reveal_recording,
            commands::retry_transcription,
            commands::get_media_url,
            commands::get_app_info,
        ])
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|error| format!("could not resolve app data directory: {error}"))?;
            std::fs::create_dir_all(&data_dir)?;
            let library = Library::open(&data_dir)?;

            let mut extra_dirs: Vec<std::path::PathBuf> = vec![data_dir.join("tools")];
            if let Ok(resource_dir) = app.path().resource_dir() {
                extra_dirs.push(resource_dir.clone());
                extra_dirs.push(resource_dir.join("tools"));
            }
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    // Windows bundles resources beside the executable; keep
                    // this fallback independent of resource_dir resolution.
                    extra_dirs.push(dir.to_path_buf());
                    extra_dirs.push(dir.join("tools"));
                }
            }
            let tools = ToolPaths::discover(&data_dir, &extra_dirs);
            // The engine's encoder settings read SONDER_FFMPEG from the
            // environment. Publish the discovered/bundled tool paths before
            // any capture session starts so Windows and installed packages use
            // the bundled binaries instead of looking for ffmpeg on PATH.
            if std::env::var_os("SONDER_FFMPEG").is_none() && tools.ffmpeg.is_file() {
                std::env::set_var("SONDER_FFMPEG", &tools.ffmpeg);
            }
            if std::env::var_os("SONDER_FFPROBE").is_none() {
                if let Some(name) = tools.ffmpeg.file_name().and_then(|name| name.to_str()) {
                    let sibling = tools
                        .ffmpeg
                        .with_file_name(name.replace("ffmpeg", "ffprobe"));
                    if sibling.is_file() {
                        std::env::set_var("SONDER_FFPROBE", &sibling);
                    }
                }
            }

            let (preview_tx, _) = tokio::sync::broadcast::channel(32);
            let handle_for_status = app.handle().clone();
            let preview_sender = preview_tx.clone();

            let engine = EngineManager::new(
                move |status| {
                    let _ = handle_for_status.emit("engine://status", &status);
                },
                move |frame| {
                    let _ = preview_sender.send(frame);
                },
            );

            let recorder = Arc::new(Recorder::new(library, engine, tools));

            // Bring back recordings that were interrupted by a crash or forced
            // quit before the UI appears. Remuxing is a stream copy and cheap.
            if let Ok(recovered) = recorder.recover_interrupted() {
                if !recovered.is_empty() {
                    let summary: Vec<String> = recovered.into_iter().map(|r| r.id).collect();
                    let _ = app.emit(
                        "library://changed",
                        serde_json::json!({ "id": null, "reason": "recovered", "ids": summary }),
                    );
                }
            }

            let server_info =
                tauri::async_runtime::block_on(server::start(Arc::clone(&recorder), preview_tx))?;

            let transcribing = Arc::new(Mutex::new(HashSet::new()));
            let (transcription_tx, mut transcription_rx) =
                tokio::sync::mpsc::unbounded_channel::<crate::state::TranscriptionJob>();
            let worker_app = app.handle().clone();
            let worker_recorder = Arc::clone(&recorder);
            let worker_transcribing = Arc::clone(&transcribing);
            std::thread::Builder::new()
                .name("sonder-transcription".into())
                .spawn(move || {
                    // One whisper process at a time keeps transcription from
                    // competing with itself or spiking CPU when several takes
                    // finish close together.
                    while let Some(job) = transcription_rx.blocking_recv() {
                        let id = job.id;
                        // The video is already available; build its poster and
                        // then run transcription as the second background step.
                        match worker_recorder.ensure_poster(&id) {
                            Ok(Some(_)) => {
                                let _ = worker_app.emit(
                                    "library://changed",
                                    serde_json::json!({ "id": id, "reason": "poster-ready" }),
                                );
                            }
                            Ok(None) => {}
                            Err(error) => {
                                eprintln!("[sonder] poster extraction failed for {id}: {error}");
                            }
                        }
                        if job.transcribe {
                            let _ = worker_recorder.library().set_transcript_running(&id);
                            let _ = worker_app.emit(
                                "library://changed",
                                serde_json::json!({ "id": id, "reason": "transcribing" }),
                            );
                            let result =
                                worker_recorder.transcribe_recording(&id, job.language.as_deref());
                            worker_transcribing.lock().remove(&id);
                            if let Err(error) = result {
                                eprintln!("[sonder] transcription failed for {id}: {error}");
                            }
                            let _ = worker_app.emit(
                                "library://changed",
                                serde_json::json!({ "id": id, "reason": "transcript-finished" }),
                            );
                        }
                    }
                })
                .map_err(|error| format!("start transcription worker: {error}"))?;

            app.manage(AppState {
                recorder,
                server: server_info,
                transcribing,
                transcription_tx,
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // When the main window is destroyed, dropping the managed engine
            // signals any active capture session to stop.
            if let tauri::WindowEvent::Destroyed = event {
                if let Some(state) = window.try_state::<AppState>() {
                    if let Some(session_id) = state.recorder.engine().current_session_id() {
                        let _ = state.recorder.cancel_preview(&session_id);
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Sonder Tide");
}
