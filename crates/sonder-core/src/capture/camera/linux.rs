//! Linux camera capture through FFmpeg's V4L2 input.
//!
//! FFmpeg handles every format V4L2 can expose, so there is no separate
//! in-process decoder. Capture is capped at 1280x720 and 24 fps while keeping
//! the source aspect ratio; the compositor receives packed RGBA frames.

use std::fs;
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};

use crate::capture::FrameSlot;
use crate::frame::RgbaFrame;
use crate::media::helper_command;

const MAX_WIDTH: f32 = 1280.0;
const MAX_HEIGHT: f32 = 720.0;
const OUTPUT_FPS: u32 = 24;
const PROBE_TIMEOUT: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy)]
struct V4l2Attempt {
    input_format: Option<&'static str>,
    size: Option<&'static str>,
    fps: Option<&'static str>,
}

/// Input preferences tried in order. The first one FFmpeg can open wins.
/// The last entry uses whatever format the driver currently has configured,
/// which is how virtual cameras (YU12, NV12, custom sizes) are captured.
const CAPTURE_ATTEMPTS: &[V4l2Attempt] = &[
    V4l2Attempt {
        input_format: Some("mjpeg"),
        size: Some("1280x720"),
        fps: Some("30"),
    },
    V4l2Attempt {
        input_format: Some("yuyv422"),
        size: Some("1280x720"),
        fps: Some("30"),
    },
    V4l2Attempt {
        input_format: None,
        size: Some("1280x720"),
        fps: Some("30"),
    },
    V4l2Attempt {
        input_format: None,
        size: None,
        fps: None,
    },
];

const DEFAULT_FORMAT: V4l2Attempt = V4l2Attempt {
    input_format: None,
    size: None,
    fps: None,
};

fn ffmpeg_binary() -> std::ffi::OsString {
    std::env::var_os("SONDER_FFMPEG").unwrap_or_else(|| "ffmpeg".into())
}

fn ffprobe_binary() -> std::ffi::OsString {
    if let Some(explicit) = std::env::var_os("SONDER_FFPROBE") {
        return explicit;
    }
    if let Some(ffmpeg) = std::env::var_os("SONDER_FFMPEG") {
        let path = Path::new(&ffmpeg);
        if let Some(name) = path.file_name().and_then(|value| value.to_str()) {
            let sibling = path.with_file_name(name.replace("ffmpeg", "ffprobe"));
            if sibling.is_file() {
                return sibling.into_os_string();
            }
        }
    }
    "ffprobe".into()
}

fn append_input_args(command: &mut Command, attempt: V4l2Attempt) {
    command.args(["-f", "v4l2"]);
    if let Some(format) = attempt.input_format {
        command.args(["-input_format", format]);
    }
    if let Some(size) = attempt.size {
        command.args(["-video_size", size]);
    }
    if let Some(fps) = attempt.fps {
        command.args(["-framerate", fps]);
    }
}

fn device_path(index: u32) -> String {
    format!("/dev/video{index}")
}

/// Ask ffprobe to open `/dev/video{index}` with the given input preferences and
/// report the negotiated frame size. Returns `None` when the node is missing,
/// output-only, busy, has no usable capture format, or does not answer in time.
fn probe_v4l2(index: u32, attempt: V4l2Attempt) -> Option<(u32, u32)> {
    let path = device_path(index);
    if !Path::new(&path).exists() {
        return None;
    }

    let mut command = helper_command(ffprobe_binary());
    command.args(["-v", "error"]);
    append_input_args(&mut command, attempt);
    command.args([
        "-i",
        &path,
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ]);
    let mut child: Child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }

    let mut stdout = child.stdout.take()?;
    let mut text = String::new();
    stdout.read_to_string(&mut text).ok()?;
    let mut numbers = text
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok());
    let width = numbers.next()?;
    let height = numbers.next()?;
    (width > 0 && height > 0).then_some((width, height))
}

fn sysfs_name(index: u32) -> Option<String> {
    let path = format!("/sys/class/video4linux/video{index}/name");
    fs::read_to_string(path)
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// List V4L2 nodes that expose a working capture format right now. Node ids are
/// the device numbers, so `/dev/videoN` is always addressable even if a camera
/// is plugged in or a virtual camera producer starts after the app launched.
pub fn list_cameras() -> Vec<(String, String)> {
    let mut indices: Vec<u32> = Vec::new();
    if let Ok(entries) = fs::read_dir("/dev") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(number) = name.strip_prefix("video") else {
                continue;
            };
            if let Ok(index) = number.parse::<u32>() {
                indices.push(index);
            }
        }
    }
    indices.sort_unstable();
    indices.dedup();

    indices
        .into_iter()
        .filter_map(|index| {
            if probe_v4l2(index, DEFAULT_FORMAT).is_none() {
                return None;
            }
            let label = sysfs_name(index).unwrap_or_else(|| format!("Camera {index}"));
            Some((index.to_string(), label))
        })
        .collect()
}

fn pick_capture_attempt(index: u32) -> Option<(V4l2Attempt, u32, u32)> {
    for attempt in CAPTURE_ATTEMPTS {
        if let Some((width, height)) = probe_v4l2(index, *attempt) {
            return Some((*attempt, width, height));
        }
    }
    None
}

/// Capture one camera as an RGBA stream from FFmpeg stdout.
///
/// When `target_size` is set (screen + camera PiP mode), FFmpeg scales and
/// center-crops directly to that final size and runs the filter graph on a
/// single thread. Camera-only mode keeps the 1280x720 cap.
pub fn capture(
    slot: &Arc<FrameSlot>,
    stop: &AtomicBool,
    device_id: &str,
    target_size: Option<(u32, u32)>,
) -> Result<()> {
    let index: u32 = device_id
        .parse()
        .map_err(|_| anyhow!("camera id '{device_id}' is not a V4L2 device number"))?;
    let path = device_path(index);
    if !Path::new(&path).exists() {
        return Err(anyhow!("camera device {path} does not exist"));
    }

    let (attempt, src_w, src_h) = pick_capture_attempt(index).ok_or_else(|| {
        anyhow!(
            "no active capture format is available on {path}. The camera may be in use, blocked by permissions, or an idle virtual-camera sink."
        )
    })?;

    let (out_w, out_h, filter) = if let Some((target_w, target_h)) = target_size {
        let filter = format!(
            "fps={OUTPUT_FPS},scale={target_w}:{target_h}:force_original_aspect_ratio=increase:flags=bilinear,crop={target_w}:{target_h},format=rgba"
        );
        (target_w, target_h, filter)
    } else {
        let factor = (MAX_WIDTH / src_w as f32)
            .min(MAX_HEIGHT / src_h as f32)
            .min(1.0);
        let out_w = (((src_w as f32 * factor) / 2.0).round().max(1.0) as u32) * 2;
        let out_h = (((src_h as f32 * factor) / 2.0).round().max(1.0) as u32) * 2;
        let filter = format!("fps={OUTPUT_FPS},scale={out_w}:{out_h}:flags=bilinear,format=rgba");
        (out_w, out_h, filter)
    };

    let mut command = helper_command(ffmpeg_binary());
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-filter_threads",
        "1",
    ]);
    append_input_args(&mut command, attempt);
    command.args([
        "-i", &path, "-an", "-vf", &filter, "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1",
    ]);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| anyhow!("could not start FFmpeg for {path}: {error}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("FFmpeg did not provide a camera stream"))?;
    let mut reader = BufReader::with_capacity(1 << 20, stdout);
    let frame_size = (out_w * out_h * 4) as usize;
    let mut buffer = vec![0u8; frame_size];

    let result = loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }
        match reader.read_exact(&mut buffer) {
            Ok(()) => {
                slot.publish(RgbaFrame::new(out_w, out_h, buffer.clone()));
            }
            Err(error) => {
                if stop.load(Ordering::Relaxed) {
                    break Ok(());
                }
                break Err(anyhow!(
                    "FFmpeg stopped delivering frames from {path}: {error}"
                ));
            }
        }
    };

    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_and_ffprobe_names_are_configured() {
        assert!(!ffmpeg_binary().is_empty());
        assert!(!ffprobe_binary().is_empty());
    }

    #[test]
    #[ignore = "requires a live V4L2 camera or virtual camera producer"]
    fn real_camera_delivers_rgba_frames() {
        let cameras = list_cameras();
        let first = cameras
            .first()
            .expect("no usable camera found on this machine");
        eprintln!("probing camera {}: {}", first.0, first.1);
        let slot = Arc::new(FrameSlot::new());
        let stop = Arc::new(AtomicBool::new(false));
        crate::capture::camera::spawn_camera(
            Arc::clone(&slot),
            Arc::clone(&stop),
            first.0.clone(),
            None,
        );

        let deadline = Instant::now() + Duration::from_secs(8);
        let mut frame = None;
        while Instant::now() < deadline {
            if let Some(latest) = slot.latest() {
                frame = Some(latest);
                break;
            }
            if let Some(error) = slot.error() {
                stop.store(true, Ordering::Relaxed);
                panic!("camera worker reported: {error}");
            }
            thread::sleep(Duration::from_millis(40));
        }
        stop.store(true, Ordering::Relaxed);
        let frame = frame.expect("camera did not deliver a frame within 8 seconds");
        eprintln!(
            "camera {} delivered {}x{} RGBA ({} bytes)",
            first.1,
            frame.width,
            frame.height,
            frame.data.len()
        );
        assert!(frame.width >= 64 && frame.height >= 64);
        assert_eq!(frame.data.len(), (frame.width * frame.height * 4) as usize);
    }
}
