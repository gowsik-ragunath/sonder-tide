//! FFmpeg integration for live encoding, remuxing, poster extraction, and audio
//! preparation for transcription.
//!
//! Video and audio are streamed to one FFmpeg process over two loopback TCP
//! connections. This behaves identically on Windows, macOS, and Linux and
//! avoids platform named-pipe code. The process is only ever spawned by Rust.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::OnceLock;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};

use crate::config::{Quality, RecordingConfig};
use crate::media::helper_command;

#[derive(Clone, Debug)]
pub struct EncoderSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub quality: Quality,
    pub audio_rate: u32,
    /// Binary name/path. Overridable with `SONDER_FFMPEG`.
    pub ffmpeg: PathBuf,
    /// `None` selects the software fallback (`libx264`). `from_config` probes
    /// available hardware encoders first and falls back to software only when
    /// no hardware encoder can actually run on this machine.
    pub video_encoder: Option<String>,
}

impl EncoderSettings {
    pub fn from_config(config: &RecordingConfig, audio_rate: u32) -> Self {
        let (width, height) = config.resolution.dimensions();
        let ffmpeg = std::env::var_os("SONDER_FFMPEG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(if cfg!(windows) {
                    "ffmpeg.exe"
                } else {
                    "ffmpeg"
                })
            });
        let video_encoder = config_encoder_override()
            .or_else(|| {
                std::env::var("SONDER_VIDEO_ENCODER")
                    .ok()
                    .filter(|value| !value.is_empty() && value != "auto")
            })
            .or_else(|| detect_hardware_encoder(&ffmpeg));
        Self {
            width,
            height,
            fps: 24,
            quality: config.quality,
            audio_rate: if audio_rate == 0 { 48_000 } else { audio_rate },
            ffmpeg,
            video_encoder,
        }
    }
}

fn config_encoder_override() -> Option<String> {
    // Reserved for a future per-recording encoder preference. Environment
    // configuration keeps the first build simple while still testable.
    None
}

/// Hardware H.264 encoders to try in order for the current platform. FFmpeg
/// builds vary by OS and vendor, so every candidate is probed with a tiny real
/// encode before it is trusted. Software `libx264` is the final fallback.
fn hardware_candidates() -> &'static [&'static str] {
    #[cfg(target_os = "linux")]
    {
        &["h264_nvenc", "h264_qsv", "h264_vaapi", "h264_amf"]
    }
    #[cfg(target_os = "windows")]
    {
        &["h264_nvenc", "h264_qsv", "h264_amf", "h264_mf"]
    }
    #[cfg(target_os = "macos")]
    {
        &["h264_videotoolbox"]
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        &[]
    }
}

fn detect_hardware_encoder(ffmpeg: &Path) -> Option<String> {
    static DETECTED: OnceLock<Option<String>> = OnceLock::new();
    DETECTED
        .get_or_init(|| {
            for candidate in hardware_candidates() {
                if probe_encoder(ffmpeg, candidate) {
                    return Some((*candidate).to_string());
                }
            }
            None
        })
        .clone()
}

/// First usable VAAPI render node, overridable with `SONDER_VAAPI_DEVICE`.
fn vaapi_device() -> Option<String> {
    if let Some(explicit) = std::env::var_os("SONDER_VAAPI_DEVICE") {
        return Some(explicit.to_string_lossy().into_owned());
    }
    #[cfg(target_os = "linux")]
    {
        let entries = std::fs::read_dir("/dev/dri").ok()?;
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("renderD"))
            .collect();
        names.sort();
        if let Some(name) = names.into_iter().next() {
            return Some(format!("/dev/dri/{name}"));
        }
    }
    None
}

/// Run a short real encode with the exact encoder options used for recording.
/// A candidate that fails here (missing driver, unsupported option, busy GPU)
/// is skipped so recording never starts with a broken encoder.
fn probe_encoder(ffmpeg: &Path, encoder: &str) -> bool {
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
    ];
    let vaapi = encoder == "h264_vaapi";
    if vaapi {
        let Some(device) = vaapi_device() else {
            return false;
        };
        args.extend(["-vaapi_device".into(), device]);
    }
    args.extend([
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        "color=c=black:s=256x144:r=30:d=0.3".into(),
    ]);
    if vaapi {
        args.extend(["-vf".into(), "format=nv12,hwupload".into()]);
    }
    args.extend([
        "-frames:v".into(),
        "6".into(),
        "-c:v".into(),
        encoder.into(),
    ]);
    args.extend(hardware_rate_args(1280, Quality::Balanced));
    args.extend([
        "-g".into(),
        "60".into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ]);
    helper_command(ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn maxrate_kbps(width: u32, quality: Quality) -> u32 {
    match (width >= 1600, quality) {
        (false, Quality::Compact) => 1_600,
        (false, Quality::Balanced) => 3_200,
        (false, Quality::High) => 5_000,
        (true, Quality::Compact) => 4_200,
        (true, Quality::Balanced) => 7_500,
        (true, Quality::High) => 12_000,
    }
}

/// Bitrate controls shared by hardware encoders. Keeping these generic avoids
/// vendor-specific private options that differ between FFmpeg versions.
fn hardware_rate_args(width: u32, quality: Quality) -> Vec<String> {
    let maxrate = maxrate_kbps(width, quality);
    vec![
        "-b:v".to_string(),
        format!("{}k", maxrate / 2),
        "-maxrate".to_string(),
        format!("{maxrate}k"),
        "-bufsize".to_string(),
        format!("{}k", maxrate * 2),
    ]
}

pub struct FfmpegEncoder {
    video_tx: Option<SyncSender<Vec<u8>>>,
    audio_tx: Option<SyncSender<Vec<u8>>>,
    video_writer: Option<JoinHandle<Result<()>>>,
    audio_writer: Option<JoinHandle<Result<()>>>,
    child: Child,
    part_path: PathBuf,
    log_path: PathBuf,
}

impl FfmpegEncoder {
    pub fn start(part_path: &Path, settings: &EncoderSettings) -> Result<Self> {
        if let Some(parent) = part_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create recording directory {}", parent.display()))?;
        }
        let log_path = part_path.with_extension("ffmpeg.log");
        let log = File::create(&log_path)
            .with_context(|| format!("create FFmpeg log {}", log_path.display()))?;

        let video_listener = TcpListener::bind(("127.0.0.1", 0)).context("bind video input")?;
        let audio_listener = TcpListener::bind(("127.0.0.1", 0)).context("bind audio input")?;
        let video_port = video_listener.local_addr()?.port();
        let audio_port = audio_listener.local_addr()?.port();

        let args = build_args(part_path, settings, video_port, audio_port);
        eprintln!("[sonder] video encoder: {}", encoder_name(settings));
        let mut command = helper_command(&settings.ffmpeg);
        command
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let child = command
            .spawn()
            .with_context(|| format!("start FFmpeg ({})", settings.ffmpeg.display()))?;

        let (video_tx, video_rx) = sync_channel::<Vec<u8>>(3);
        let (audio_tx, audio_rx) = sync_channel::<Vec<u8>>(8);
        let video_writer = spawn_writer(video_listener, video_rx, "video");
        let audio_writer = spawn_writer(audio_listener, audio_rx, "audio");

        Ok(Self {
            video_tx: Some(video_tx),
            audio_tx: Some(audio_tx),
            video_writer: Some(video_writer),
            audio_writer: Some(audio_writer),
            child,
            part_path: part_path.to_path_buf(),
            log_path,
        })
    }

    /// Send one NV12 frame. This blocks when FFmpeg is behind, applying
    /// backpressure to the compositor instead of dropping frames.
    pub fn send_video(&self, nv12: &[u8]) -> Result<()> {
        let tx = self
            .video_tx
            .as_ref()
            .ok_or_else(|| anyhow!("encoder is finishing"))?;
        tx.send(nv12.to_vec())
            .map_err(|_| anyhow!("FFmpeg video input closed unexpectedly"))
    }

    /// Send mono `f32` samples at the configured audio rate.
    pub fn send_audio(&self, samples: &[f32]) -> Result<()> {
        let tx = self
            .audio_tx
            .as_ref()
            .ok_or_else(|| anyhow!("encoder is finishing"))?;
        let mut bytes = Vec::with_capacity(samples.len() * 4);
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        tx.send(bytes)
            .map_err(|_| anyhow!("FFmpeg audio input closed unexpectedly"))
    }

    pub fn part_path(&self) -> &Path {
        &self.part_path
    }

    /// Close both raw streams and wait for FFmpeg to finalize the MP4.
    pub fn finish(mut self) -> Result<()> {
        self.video_tx.take();
        self.audio_tx.take();

        let video_result = join_writer(self.video_writer.take(), "video");
        let audio_result = join_writer(self.audio_writer.take(), "audio");
        let status = wait_with_timeout(&mut self.child, Duration::from_secs(20))?;

        // On failure, keep the fragmented part file for startup recovery.
        if let Err(error) = video_result {
            bail!("{error}");
        }
        if let Err(error) = audio_result {
            bail!("{error}");
        }
        if !status.success() {
            let tail = log_tail(&self.log_path);
            bail!(
                "FFmpeg exited with status {} while finishing: {}",
                status,
                tail
            );
        }
        if !self.part_path.exists() {
            bail!(
                "FFmpeg finished without writing {}",
                self.part_path.display()
            );
        }
        Ok(())
    }
}

fn join_writer(handle: Option<JoinHandle<Result<()>>>, label: &str) -> Result<()> {
    match handle {
        None => Ok(()),
        Some(handle) => match handle.join() {
            Ok(result) => result.with_context(|| format!("{label} stream writer failed")),
            Err(_) => bail!("{label} stream writer panicked"),
        },
    }
}

fn spawn_writer(
    listener: TcpListener,
    rx: Receiver<Vec<u8>>,
    label: &'static str,
) -> JoinHandle<Result<()>> {
    thread::Builder::new()
        .name(format!("ffmpeg-{label}-input"))
        .spawn(move || -> Result<()> {
            let stream = accept_with_timeout(listener, Duration::from_secs(15))
                .with_context(|| format!("FFmpeg did not connect to the {label} input"))?;
            stream.set_nodelay(true).ok();
            let mut writer = BufWriter::with_capacity(1 << 20, stream);
            while let Ok(chunk) = rx.recv() {
                writer
                    .write_all(&chunk)
                    .with_context(|| format!("write {label} chunk to FFmpeg"))?;
                if label == "audio" {
                    writer.flush().context("flush audio chunk to FFmpeg")?;
                }
            }
            writer
                .flush()
                .with_context(|| format!("flush {label} stream"))?;
            Ok(())
        })
        .expect("spawn FFmpeg input writer")
}

fn accept_with_timeout(listener: TcpListener, timeout: Duration) -> Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                return Ok(stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    bail!("timed out waiting for connection");
                }
                thread::sleep(Duration::from_millis(4));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Result<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("FFmpeg did not finish within {} seconds", timeout.as_secs());
        }
        thread::sleep(Duration::from_millis(15));
    }
}

fn log_tail(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return String::new();
    };
    let tail: Vec<&str> = text.lines().rev().take(6).collect();
    tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

fn encoder_name(settings: &EncoderSettings) -> String {
    settings
        .video_encoder
        .clone()
        .unwrap_or_else(|| "libx264".to_string())
}

fn build_args(
    part_path: &Path,
    settings: &EncoderSettings,
    video_port: u16,
    audio_port: u16,
) -> Vec<String> {
    let encoder = encoder_name(settings);
    let is_vaapi = encoder == "h264_vaapi";
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-nostdin".into(),
        "-y".into(),
    ];
    if is_vaapi {
        // Without a render node FFmpeg would fail; fall back to the device
        // name only when the caller explicitly selected VAAPI via env.
        let device = vaapi_device().unwrap_or_else(|| "/dev/dri/renderD128".to_string());
        args.extend(["-vaapi_device".into(), device]);
    }
    args.extend([
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "nv12".into(),
        "-video_size".into(),
        format!("{}x{}", settings.width, settings.height),
        "-framerate".into(),
        settings.fps.to_string(),
        "-i".into(),
        format!("tcp://127.0.0.1:{video_port}"),
        "-f".into(),
        "f32le".into(),
        "-ar".into(),
        settings.audio_rate.to_string(),
        "-ac".into(),
        "1".into(),
        "-i".into(),
        format!("tcp://127.0.0.1:{audio_port}"),
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        "1:a:0".into(),
        "-c:v".into(),
        encoder.clone(),
    ]);

    let maxrate_kbps = maxrate_kbps(settings.width, settings.quality);

    if encoder == "libx264" {
        // 1080p30 has to keep up with wall-clock time on ordinary desktops.
        // The faster presets cost some compression efficiency, but they keep
        // frame delivery real-time; 720p has enough headroom for slower ones.
        let (preset, crf) = match (settings.height >= 1080, settings.quality) {
            (true, Quality::Compact) => ("ultrafast", 28),
            (true, Quality::Balanced) => ("ultrafast", 24),
            (true, Quality::High) => ("superfast", 21),
            (false, Quality::Compact) => ("veryfast", 29),
            (false, Quality::Balanced) => ("veryfast", 24),
            (false, Quality::High) => ("fast", 20),
        };
        args.extend([
            "-preset".to_string(),
            preset.to_string(),
            "-tune".to_string(),
            "zerolatency".to_string(),
            "-crf".to_string(),
            crf.to_string(),
            "-maxrate".to_string(),
            format!("{maxrate_kbps}k"),
            "-bufsize".to_string(),
            format!("{}k", maxrate_kbps * 2),
            "-profile:v".to_string(),
            "high".to_string(),
        ]);
    } else {
        // Hardware H.264 encoders accept software NV12 frames directly, except
        // VAAPI which requires a hardware upload filter. Bitrate controls stay
        // generic so the same path works across vendors and FFmpeg versions.
        if is_vaapi {
            args.extend(["-vf".to_string(), "format=nv12,hwupload".to_string()]);
        }
        args.extend(hardware_rate_args(settings.width, settings.quality));
    }

    let gop = (settings.fps * 2).to_string();
    if !is_vaapi {
        args.extend(["-pix_fmt".to_string(), "yuv420p".to_string()]);
    }
    args.extend([
        "-g".to_string(),
        gop.clone(),
        "-keyint_min".to_string(),
        gop,
    ]);
    if encoder == "libx264" {
        args.extend(["-sc_threshold".to_string(), "0".to_string()]);
    }
    args.extend([
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        match settings.width >= 1600 {
            true => "160k".to_string(),
            false => "128k".to_string(),
        },
        "-ac".to_string(),
        "2".to_string(),
        "-ar".to_string(),
        "48000".to_string(),
        "-movflags".to_string(),
        "+frag_keyframe+empty_moov+default_base_moof".to_string(),
        "-f".to_string(),
        "mp4".to_string(),
        part_path.to_string_lossy().to_string(),
    ]);
    args
}

/// Remux a finalized or crash-interrupted fragmented MP4 into a faststart MP4.
/// No re-encoding happens, so this is quick even for long recordings.
pub fn remux_faststart(ffmpeg: &Path, input: &Path, output: &Path) -> Result<()> {
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let output_status = helper_command(ffmpeg)
        .args([
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-nostdin".into(),
            "-y".into(),
            "-fflags".into(),
            "+genpts".into(),
            "-i".into(),
            input.to_string_lossy().to_string(),
            "-map".into(),
            "0".into(),
            "-c".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            output.to_string_lossy().to_string(),
        ])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("run FFmpeg remux ({})", ffmpeg.display()))?;
    if !output_status.status.success() {
        bail!(
            "FFmpeg remux failed: {}",
            String::from_utf8_lossy(&output_status.stderr).trim()
        );
    }
    Ok(())
}

/// Extract a single JPEG poster frame from the finished video.
pub fn extract_poster(ffmpeg: &Path, video: &Path, poster: &Path) -> Result<()> {
    let status = helper_command(ffmpeg)
        .args([
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-nostdin".into(),
            "-y".into(),
            "-ss".into(),
            "0.6".into(),
            "-i".into(),
            video.to_string_lossy().to_string(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=960:-2".into(),
            "-q:v".into(),
            "3".into(),
            poster.to_string_lossy().to_string(),
        ])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("run FFmpeg poster extraction ({})", ffmpeg.display()))?;
    if !status.status.success() {
        bail!(
            "FFmpeg poster extraction failed: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        );
    }
    Ok(())
}

/// Extract mono 16 kHz PCM WAV for whisper.cpp.
pub fn extract_transcription_audio(ffmpeg: &Path, video: &Path, wav: &Path) -> Result<()> {
    let status = helper_command(ffmpeg)
        .args([
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-nostdin".into(),
            "-y".into(),
            "-i".into(),
            video.to_string_lossy().to_string(),
            "-vn".into(),
            "-ac".into(),
            "1".into(),
            "-ar".into(),
            "16000".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            wav.to_string_lossy().to_string(),
        ])
        .stdin(Stdio::null())
        .output()
        .with_context(|| "run FFmpeg audio extraction")?;
    if !status.status.success() {
        bail!(
            "FFmpeg audio extraction failed: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        );
    }
    Ok(())
}

/// Soft-mux a WebVTT subtitle track into a copy of the final video.
pub fn attach_subtitles(ffmpeg: &Path, video: &Path, vtt: &Path, output: &Path) -> Result<()> {
    let status = helper_command(ffmpeg)
        .args([
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-nostdin".into(),
            "-y".into(),
            "-i".into(),
            video.to_string_lossy().to_string(),
            "-i".into(),
            vtt.to_string_lossy().to_string(),
            "-map".into(),
            "0".into(),
            "-map".into(),
            "1:0".into(),
            "-c".into(),
            "copy".into(),
            "-c:s".into(),
            "mov_text".into(),
            "-metadata:s:s:0".into(),
            "language=eng".into(),
            "-movflags".into(),
            "+faststart".into(),
            output.to_string_lossy().to_string(),
        ])
        .stdin(Stdio::null())
        .output()
        .with_context(|| "run FFmpeg subtitle mux")?;
    if !status.status.success() {
        bail!(
            "FFmpeg subtitle mux failed: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Resolution;
    use std::process::Command;

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    #[test]
    fn argument_builder_requests_fragmented_mp4_and_fast_encoding() {
        let settings = EncoderSettings {
            width: 1280,
            height: 720,
            fps: 30,
            quality: Quality::Balanced,
            audio_rate: 48_000,
            ffmpeg: PathBuf::from("ffmpeg"),
            video_encoder: None,
        };
        let args = build_args(
            Path::new("/tmp/out/recording.part.mp4"),
            &settings,
            1234,
            1235,
        );
        assert!(args.windows(2).any(|w| w == ["-c:v", "libx264"]));
        assert!(args
            .iter()
            .any(|a| a == "+frag_keyframe+empty_moov+default_base_moof"));
        assert!(args.contains(&"tcp://127.0.0.1:1234".to_string()));
        assert!(args.contains(&"tcp://127.0.0.1:1235".to_string()));
        assert_eq!(args.last().unwrap(), "/tmp/out/recording.part.mp4");
    }

    #[test]
    fn live_pipeline_records_remuxes_and_extracts_a_poster() {
        if !ffmpeg_available() {
            eprintln!("skipping FFmpeg integration test: ffmpeg not found");
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let part = temp.path().join("recording.part.mp4");
        let settings = EncoderSettings {
            width: 640,
            height: 360,
            fps: 30,
            quality: Quality::Compact,
            audio_rate: 48_000,
            ffmpeg: PathBuf::from("ffmpeg"),
            video_encoder: None,
        };
        let encoder = FfmpegEncoder::start(&part, &settings).unwrap();
        // 45 frames = 1.5 seconds. Use a smoothly changing pattern so fragments
        // and keyframes exercise the real code path.
        let mut compositor = crate::compose::Compositor::new(640, 360).unwrap();
        let start = Instant::now();
        for i in 0..45u32 {
            let frame = crate::capture::synthetic::demo_frame(false, i as f32 / 30.0, 640, 360);
            compositor.composite(
                Some(&frame),
                None,
                false,
                crate::config::PipCorner::BottomRight,
                &[],
            );
            encoder.send_video(compositor.nv12()).unwrap();
            let audio = vec![0.05f32; 1600];
            encoder.send_audio(&audio).unwrap();
            // Keep the test from outrunning the pipe too aggressively.
            if i % 15 == 14 {
                thread::sleep(Duration::from_millis(50));
            }
        }
        encoder.finish().unwrap();
        assert!(part.exists());

        let video = temp.path().join("video.mp4");
        remux_faststart(Path::new("ffmpeg"), &part, &video).unwrap();
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,width,height,nb_frames",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1",
                video.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        let info = String::from_utf8_lossy(&probe.stdout);
        assert!(info.contains("codec_name=h264"), "{info}");
        assert!(info.contains("width=640"), "{info}");
        assert!(info.contains("height=360"), "{info}");
        // Stream durations should be close to 1.5 seconds.
        let duration: f64 = info
            .lines()
            .find_map(|line| line.strip_prefix("duration="))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0.0);
        assert!(
            (duration - 1.5).abs() < 0.25,
            "unexpected duration {duration}"
        );
        eprintln!("encoded and remuxed in {:?}", start.elapsed());

        let poster = temp.path().join("poster.jpg");
        extract_poster(Path::new("ffmpeg"), &video, &poster).unwrap();
        let bytes = std::fs::read(&poster).unwrap();
        assert_eq!(&bytes[..2], &[0xff, 0xd8]);

        let _ = Resolution::P720;
    }
}
