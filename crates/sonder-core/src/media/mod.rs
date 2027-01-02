//! External tool discovery. FFmpeg is expected on `PATH` (or set through
//! `SONDER_FFMPEG`); whisper.cpp and its model are optional until
//! transcription is requested.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct ToolPaths {
    pub ffmpeg: PathBuf,
    pub whisper_bin: Option<PathBuf>,
    pub whisper_model: Option<PathBuf>,
}

impl ToolPaths {
    pub fn discover(data_root: &Path, extra_dirs: &[PathBuf]) -> Self {
        let ffmpeg_name = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let ffmpeg = if let Some(explicit) = std::env::var_os("SONDER_FFMPEG") {
            PathBuf::from(explicit)
        } else {
            let mut candidates = Vec::new();
            for dir in std::iter::once(data_root.join("tools"))
                .chain(extra_dirs.iter().cloned())
                .chain(extra_dirs.iter().map(|dir| dir.join("tools")))
            {
                candidates.push(dir.join(ffmpeg_name));
            }
            candidates
                .into_iter()
                .find(|path| path.is_file())
                .unwrap_or_else(|| PathBuf::from(ffmpeg_name))
        };

        let whisper_names = if cfg!(windows) {
            ["whisper-cli.exe", "main.exe"]
        } else {
            ["whisper-cli", "main"]
        };
        let model_names = [
            "ggml-base-q5_1.bin",
            "ggml-base-q8_0.bin",
            "ggml-base.bin",
            "ggml-small.bin",
            "ggml-base.en.bin",
            "ggml-tiny.bin",
            "ggml-tiny.en.bin",
        ];

        let mut whisper_bin = std::env::var_os("SONDER_WHISPER_BIN").map(PathBuf::from);
        let mut whisper_model = std::env::var_os("SONDER_WHISPER_MODEL").map(PathBuf::from);

        let mut whisper_candidates: Vec<PathBuf> = Vec::new();
        let mut model_candidates: Vec<PathBuf> = Vec::new();

        let tool_dirs = [
            data_root.join("tools"),
            data_root.join("tools").join("whisper"),
            data_root.join("models"),
        ];
        for dir in &tool_dirs {
            for name in &whisper_names {
                whisper_candidates.push(dir.join(name));
            }
            for name in &model_names {
                model_candidates.push(dir.join(name));
            }
        }

        for dir in extra_dirs {
            for name in &whisper_names {
                whisper_candidates.push(dir.join(name));
                whisper_candidates.push(dir.join("whisper").join(name));
                whisper_candidates.push(dir.join("binaries").join("whisper").join(name));
            }
            for name in &model_names {
                model_candidates.push(dir.join(name));
                model_candidates.push(dir.join("models").join(name));
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            let mut bases: Vec<PathBuf> = vec![cwd.clone()];
            if let Some(parent) = cwd.parent() {
                bases.push(parent.to_path_buf());
            }
            if let Some(parent) = cwd.parent().and_then(|p| p.parent()) {
                bases.push(parent.to_path_buf());
            }
            for base in bases {
                for name in &whisper_names {
                    whisper_candidates.push(base.join("binaries").join("whisper").join(name));
                    whisper_candidates.push(
                        base.join("src-tauri")
                            .join("binaries")
                            .join("whisper")
                            .join(name),
                    );
                    whisper_candidates.push(
                        base.join(".tools")
                            .join("whisper.cpp")
                            .join("build")
                            .join("bin")
                            .join(name),
                    );
                    whisper_candidates
                        .push(base.join(".tools").join("whisper").join("bin").join(name));
                }
                for name in &model_names {
                    model_candidates.push(base.join("models").join(name));
                    model_candidates.push(base.join(".tools").join("models").join(name));
                }
            }
        }

        if whisper_bin.as_ref().is_none_or(|path| !path.is_file()) {
            whisper_bin = whisper_candidates.into_iter().find(|path| path.is_file());
        }
        if whisper_model.as_ref().is_none_or(|path| !path.is_file()) {
            whisper_model = model_candidates.into_iter().find(|path| path.is_file());
        }

        Self {
            ffmpeg,
            whisper_bin,
            whisper_model,
        }
    }

    pub fn transcription_ready(&self) -> bool {
        self.whisper_bin.as_ref().is_some_and(|p| p.is_file())
            && self.whisper_model.as_ref().is_some_and(|p| p.is_file())
    }
}

/// Build a command for an external helper (FFmpeg, ffprobe, whisper-cli)
/// without inheriting an AppImage's bundled `LD_LIBRARY_PATH`. Bundled tools
/// find their own libraries via static linking or `$ORIGIN` runpaths, while
/// system tools must resolve libraries from the host instead of mixing in
/// AppImage libraries from another distro.
pub fn helper_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(target_os = "linux")]
    command.env_remove("LD_LIBRARY_PATH");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
