//! Native capture backends and the shared slots the engine consumes.
//!
//! Platform-specific work lives in this module tree. The engine only knows
//! about `FrameSlot`s and an `AudioSlot`, so capture implementations can be
//! swapped or tested with generated sources.

pub mod camera;
pub mod microphone;
pub mod screen;
pub mod slots;
pub mod synthetic;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::config::RecordingConfig;

pub use slots::{AudioSlot, FrameSlot};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceLists {
    pub screens: Vec<SourceOption>,
    pub cameras: Vec<SourceOption>,
    pub microphones: Vec<SourceOption>,
    pub platform: String,
    pub screen_hint: String,
}

/// Enumerate devices cheaply. Screen capture selection happens later through
/// the system flow, so displays are represented by a single entry.
pub fn list_devices() -> DeviceLists {
    let screens = screen::list_screens()
        .into_iter()
        .map(|(id, label)| SourceOption { id, label })
        .collect();

    let cameras = camera::list_cameras()
        .into_iter()
        .map(|(id, label)| SourceOption { id, label })
        .collect();

    let microphones = microphone::list_microphones()
        .into_iter()
        .map(|(id, label)| SourceOption { id, label })
        .collect();

    let (platform, screen_hint) = screen_hint();
    DeviceLists {
        screens,
        cameras,
        microphones,
        platform: platform.into(),
        screen_hint: screen_hint.into(),
    }
}

fn screen_hint() -> (&'static str, &'static str) {
    #[cfg(target_os = "linux")]
    {
        (
            "linux",
            "Wayland opens the system screen picker when capture starts. On X11 the primary display is captured directly.",
        )
    }
    #[cfg(target_os = "macos")]
    {
        (
            "macos",
            "macOS asks for Screen Recording permission the first time. You may need to relaunch Sonder Tide after granting it.",
        )
    }
    #[cfg(target_os = "windows")]
    {
        (
            "windows",
            "The primary display is captured with Windows Graphics Capture.",
        )
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        (
            "unknown",
            "Screen capture support has not been verified on this system.",
        )
    }
}

/// A running set of capture workers. Dropping this value stops all of them.
pub struct CaptureRuntime {
    pub screen: Option<Arc<FrameSlot>>,
    pub camera: Option<Arc<FrameSlot>>,
    pub audio: Arc<AudioSlot>,
    pub microphone_enabled: bool,
    stop: Arc<AtomicBool>,
}

impl CaptureRuntime {
    pub fn start(config: &RecordingConfig) -> anyhow::Result<Self> {
        config.validate()?;
        let stop = Arc::new(AtomicBool::new(false));
        let audio = Arc::new(AudioSlot::default());
        let mut runtime = Self {
            screen: None,
            camera: None,
            audio: Arc::clone(&audio),
            microphone_enabled: config.has_microphone(),
            stop,
        };

        if config.use_demo {
            if config.has_screen() {
                let slot = Arc::new(FrameSlot::new());
                screen::demo_screen(Arc::clone(&slot), Arc::clone(&runtime.stop));
                runtime.screen = Some(slot);
            }
            if config.has_camera() {
                let slot = Arc::new(FrameSlot::new());
                camera::demo_camera(Arc::clone(&slot), Arc::clone(&runtime.stop));
                runtime.camera = Some(slot);
            }
            if config.has_microphone() {
                microphone::demo_microphone(Arc::clone(&audio), Arc::clone(&runtime.stop));
            }
            return Ok(runtime);
        }

        if config.has_screen() {
            let slot = Arc::new(FrameSlot::new());
            let source_id = config
                .screen_source
                .clone()
                .unwrap_or_else(|| "display".into());
            #[cfg(target_os = "linux")]
            {
                // xcap's Wayland backend reads this before opening the screen
                // recorder. Window mode forces the desktop portal picker and
                // asks it for a single window instead of a monitor.
                let mode = match config.screen_capture_mode {
                    crate::config::ScreenCaptureMode::Window => "window",
                    crate::config::ScreenCaptureMode::Display => "monitor",
                };
                std::env::set_var("XCAP_WAYLAND_SOURCE", mode);
            }
            screen::spawn_screen(Arc::clone(&slot), Arc::clone(&runtime.stop), source_id);
            runtime.screen = Some(slot);
        }
        if let Some(id) = &config.camera_source {
            let slot = Arc::new(FrameSlot::new());
            // In screen + camera layouts the PiP is small, so ask the camera
            // backend for that final size instead of decoding and piping a
            // full 1280x720 frame the compositor would immediately shrink.
            let target = if config.has_screen() {
                let (width, height) = config.resolution.dimensions();
                Some(crate::compose::pip_size(width, height))
            } else {
                None
            };
            camera::spawn_camera(
                Arc::clone(&slot),
                Arc::clone(&runtime.stop),
                id.clone(),
                target,
            );
            runtime.camera = Some(slot);
        }
        if let Some(id) = &config.microphone_source {
            let index: usize = id
                .parse()
                .map_err(|_| anyhow::anyhow!("invalid microphone id '{id}'"))?;
            microphone::spawn_microphone(Arc::clone(&audio), Arc::clone(&runtime.stop), index);
        }

        Ok(runtime)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn errors(&self) -> Vec<String> {
        let mut errors = self.video_errors();
        if let Some(error) = self.audio.error() {
            errors.push(error);
        }
        errors
    }

    /// Video source errors only. Audio failures are recoverable (silent
    /// track), so they must never block starting or continuing a recording.
    pub fn video_errors(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if let Some(slot) = &self.screen {
            if let Some(error) = slot.error() {
                errors.push(error);
            }
        }
        if let Some(slot) = &self.camera {
            if let Some(error) = slot.error() {
                errors.push(error);
            }
        }
        errors
    }

    pub fn screen_ready(&self) -> bool {
        self.screen.as_ref().is_some_and(|slot| slot.has_frame())
    }

    pub fn camera_ready(&self) -> bool {
        self.camera.as_ref().is_some_and(|slot| slot.has_frame())
    }
}

impl Drop for CaptureRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}
