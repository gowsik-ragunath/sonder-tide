//! Camera capture for Windows and macOS through nokhwa.
//!
//! Linux uses the FFmpeg V4L2 backend exclusively (see `linux.rs`). This
//! module preserves the cross-platform nokhwa path for Windows and macOS until
//! FFmpeg-based DirectShow and AVFoundation enumeration can be verified on real
//! hardware.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use nokhwa::pixel_format::RgbAFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
};
use nokhwa::Camera;

use crate::capture::FrameSlot;
use crate::frame::RgbaFrame;

fn open_camera(index: u32) -> Result<Camera> {
    let candidates = [
        CameraFormat::new_from(1280, 720, FrameFormat::MJPEG, 30),
        CameraFormat::new_from(1280, 720, FrameFormat::YUYV, 30),
        CameraFormat::new_from(1280, 720, FrameFormat::NV12, 30),
        CameraFormat::new_from(640, 480, FrameFormat::YUYV, 30),
    ];
    let mut last_error = None;
    for preferred in candidates {
        let requested = RequestedFormat::new::<RgbAFormat>(RequestedFormatType::Closest(preferred));
        match Camera::new(CameraIndex::Index(index), requested) {
            Ok(camera) => return Ok(camera),
            Err(error) => last_error = Some(error),
        }
    }
    let fallback =
        RequestedFormat::new::<RgbAFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    Camera::new(CameraIndex::Index(index), fallback).map_err(|error| {
        let detail = last_error
            .map(|value| value.to_string())
            .unwrap_or_else(|| "no matching format".into());
        anyhow!(
            "could not open camera {index}: {error} ({detail}). Check that it is connected, not in use by another app, allowed in system privacy settings, and that it exposes a supported video capture format."
        )
    })
}

pub fn list_cameras() -> Vec<(String, String)> {
    match nokhwa::query(ApiBackend::Auto) {
        Ok(cameras) => cameras
            .into_iter()
            .filter_map(|camera| match camera.index() {
                CameraIndex::Index(index) => Some((index.to_string(), camera.human_name())),
                CameraIndex::String(_) => None,
            })
            .collect(),
        Err(error) => {
            eprintln!("[sonder] camera enumeration failed: {error}");
            Vec::new()
        }
    }
}

pub fn capture(
    slot: &Arc<FrameSlot>,
    stop: &AtomicBool,
    device_id: &str,
    _target_size: Option<(u32, u32)>,
) -> Result<()> {
    let index: u32 = device_id
        .parse()
        .map_err(|_| anyhow!("camera id '{device_id}' is not a camera index"))?;
    let mut camera = open_camera(index)?;
    camera
        .open_stream()
        .map_err(|error| anyhow!(error.to_string()))?;

    let mut failures = 0u32;
    while !stop.load(Ordering::Relaxed) {
        match camera.frame() {
            Ok(buffer) => {
                failures = 0;
                let resolution = buffer.resolution();
                let width = resolution.width_x;
                let height = resolution.height_y;
                let mut rgba = vec![0u8; width as usize * height as usize * 4];
                if let Err(error) = buffer.decode_image_to_buffer::<RgbAFormat>(&mut rgba) {
                    slot.set_error(format!("Camera frame could not be decoded: {error}"));
                    thread::sleep(Duration::from_millis(40));
                    continue;
                }
                slot.publish(RgbaFrame::new(width, height, rgba));
            }
            Err(error) => {
                failures += 1;
                if failures >= 45 {
                    return Err(anyhow!("camera stopped delivering frames: {error}"));
                }
                thread::sleep(Duration::from_millis(40));
            }
        }
    }

    let _ = camera.stop_stream();
    Ok(())
}
