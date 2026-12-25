use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use xcap::Monitor;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use xcap::VideoRecorderOptions;

use crate::capture::synthetic;
use crate::capture::FrameSlot;
use crate::frame::RgbaFrame;

/// Start the display capture worker.
///
/// The worker owns the platform capture session (`xcap`: X11/Wayland on Linux,
/// ScreenCaptureKit on macOS, Windows Graphics Capture/DXGI on Windows). The
/// function returns immediately; failures are published through the frame slot
/// so a permission prompt or failed capture never blocks a Tauri command.
pub fn spawn_screen(slot: Arc<FrameSlot>, stop: Arc<AtomicBool>, source_id: String) {
    if let Err(error) = thread::Builder::new()
        .name("screen-capture".into())
        .spawn(move || {
            if let Err(error) = capture_loop(&slot, &stop, &source_id) {
                slot.set_error(format!("Screen capture failed: {error}"));
            }
        })
    {
        eprintln!("[sonder] could not start screen worker: {error}");
    }
}

fn capture_loop(slot: &Arc<FrameSlot>, stop: &AtomicBool, source_id: &str) -> Result<()> {
    let monitors = Monitor::all().map_err(|error| anyhow!(error.to_string()))?;
    if monitors.is_empty() {
        return Err(anyhow!("no displays are available for capture"));
    }
    let monitor = monitors
        .iter()
        .find(|monitor| {
            monitor
                .id()
                .map(|id| id.to_string() == source_id)
                .unwrap_or(false)
        })
        .unwrap_or(&monitors[0])
        .clone();

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let (recorder, receiver) = {
        let options = VideoRecorderOptions::default()
            .fps(30)
            .captures_cursor(true)
            .excludes_own_windows(true)
            .channel_capacity(2);
        monitor
            .video_recorder_with_options(options)
            .map_err(|error| anyhow!("could not create display recorder: {error}"))?
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let (recorder, receiver) = monitor
        .video_recorder()
        .map_err(|error| anyhow!("could not create display recorder: {error}"))?;
    recorder
        .start()
        .map_err(|error| anyhow!("could not start display recorder: {error}"))?;

    while !stop.load(Ordering::Relaxed) {
        match receiver.recv_timeout(Duration::from_millis(250)) {
            Ok(frame) => {
                // SDR capture is guaranteed to deliver packed RGBA. HDR frames
                // are requested nowhere, so an empty raw buffer is ignored.
                if !frame.raw.is_empty() && frame.width > 0 && frame.height > 0 {
                    slot.publish(RgbaFrame::new(frame.width, frame.height, frame.raw));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if !stop.load(Ordering::Relaxed) {
                    return Err(anyhow!("display capture ended unexpectedly"));
                }
                break;
            }
        }
    }

    let _ = recorder.stop();
    Ok(())
}

/// List available displays for the source picker. If the platform needs an
/// authorization step that is only available when capture starts (some Wayland
/// compositors), return a single "Entire display" entry.
pub fn list_screens() -> Vec<(String, String)> {
    match Monitor::all() {
        Ok(monitors) if !monitors.is_empty() => monitors
            .into_iter()
            .enumerate()
            .map(|(index, monitor)| {
                let id = monitor
                    .id()
                    .map(|id| id.to_string())
                    .unwrap_or_else(|_| format!("display-{index}"));
                let label = match (monitor.name(), monitor.width(), monitor.height()) {
                    (Ok(name), Ok(width), Ok(height)) if !name.trim().is_empty() => {
                        format!("{name} · {width}×{height}")
                    }
                    (_, Ok(width), Ok(height)) => format!("Display {index} · {width}×{height}"),
                    _ => format!("Display {}", index + 1),
                };
                (id, label)
            })
            .collect(),
        _ => vec![("display".into(), "Entire display".into())],
    }
}

pub fn demo_screen(slot: Arc<FrameSlot>, stop: Arc<AtomicBool>) {
    synthetic::spawn_video_demo(slot, stop, false);
}
