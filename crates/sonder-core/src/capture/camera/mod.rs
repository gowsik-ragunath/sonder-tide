//! Camera capture adapters.
//!
//! On Linux every camera is opened through FFmpeg's V4L2 input. That covers
//! every pixel format the kernel driver exposes (MJPEG, YUYV, NV12, YU12/I420,
//! and more), including virtual cameras, so there is only one Linux capture
//! path. Windows and macOS use nokhwa for now; their FFmpeg-backed enumeration
//! and capture paths still need real-hardware verification.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;

use crate::capture::synthetic;
use crate::capture::FrameSlot;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod nokhwa_backend;

#[cfg(target_os = "linux")]
use linux as backend;
#[cfg(not(target_os = "linux"))]
use nokhwa_backend as backend;

/// Start the camera worker for an opaque camera id returned by `list_cameras`.
/// On Linux the id is the V4L2 device number (`/dev/videoN`); elsewhere it is
/// the nokhwa camera index.
pub fn spawn_camera(
    slot: Arc<FrameSlot>,
    stop: Arc<AtomicBool>,
    device_id: String,
    target_size: Option<(u32, u32)>,
) {
    if let Err(error) = thread::Builder::new()
        .name("camera-capture".into())
        .spawn(move || {
            if let Err(error) = backend::capture(&slot, &stop, &device_id, target_size) {
                slot.set_error(format!("Camera capture failed: {error}"));
            }
        })
    {
        eprintln!("[sonder] could not start camera worker: {error}");
    }
}

/// List cameras that can actually deliver frames. Unusable device nodes (for
/// example an idle output-only `v4l2loopback` sink) are filtered out.
pub fn list_cameras() -> Vec<(String, String)> {
    backend::list_cameras()
}

pub fn demo_camera(slot: Arc<FrameSlot>, stop: Arc<AtomicBool>) {
    synthetic::spawn_video_demo(slot, stop, true);
}
