use serde::{Deserialize, Serialize};

/// Everything the recording engine needs to know before it opens devices.
///
/// The same structure is sent by the React recorder and stored with the
/// recording row. Keep field names in sync with `src/lib/contracts.ts`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecordingConfig {
    /// Replaces selected hardware with generated test sources. Used by the
    /// "Test pattern" switch and by automated tests.
    #[serde(default)]
    pub use_demo: bool,
    /// `"display"` or a platform-specific display id. `None` disables the source.
    #[serde(default)]
    pub screen_source: Option<String>,
    /// Camera index as a string. `None` disables the source.
    #[serde(default)]
    pub camera_source: Option<String>,
    /// Microphone index as a string. `None` records silence.
    #[serde(default)]
    pub microphone_source: Option<String>,
    #[serde(default)]
    pub resolution: Resolution,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default)]
    pub pip_corner: PipCorner,
    /// Reserved for the detection milestone. The engine accepts the flag now
    /// so configuration stays forward-compatible.
    #[serde(default)]
    pub detection: bool,
    /// Spoken language for final captions. `None` or `"auto"` detects it.
    #[serde(default)]
    pub transcription_language: Option<String>,
    /// Capture the whole display or a single window. On Wayland window mode
    /// opens the desktop portal's window picker.
    #[serde(default)]
    pub screen_capture_mode: ScreenCaptureMode,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            use_demo: false,
            screen_source: Some("display".into()),
            camera_source: None,
            microphone_source: None,
            resolution: Resolution::P1080,
            quality: Quality::Balanced,
            pip_corner: PipCorner::BottomRight,
            detection: false,
            transcription_language: None,
            screen_capture_mode: ScreenCaptureMode::Display,
        }
    }
}

impl RecordingConfig {
    pub fn has_screen(&self) -> bool {
        self.screen_source.is_some()
    }

    pub fn has_camera(&self) -> bool {
        self.camera_source.is_some()
    }

    pub fn has_microphone(&self) -> bool {
        self.microphone_source.is_some()
    }

    pub fn has_video(&self) -> bool {
        self.has_screen() || self.has_camera()
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if !self.has_video() {
            return Err(ConfigError::NoVideoSource);
        }
        if self.use_demo {
            return Ok(());
        }
        if self.has_screen() && self.screen_source.as_deref().is_some_and(str::is_empty) {
            return Err(ConfigError::UnknownScreen);
        }
        if let Some(id) = &self.camera_source {
            if id.is_empty() {
                return Err(ConfigError::InvalidCamera(id.clone()));
            }
        }
        if let Some(id) = &self.microphone_source {
            if id.parse::<usize>().is_err() {
                return Err(ConfigError::InvalidMicrophone(id.clone()));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ScreenCaptureMode {
    #[default]
    Display,
    Window,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Resolution {
    #[serde(rename = "720p")]
    P720,
    #[default]
    #[serde(rename = "1080p")]
    P1080,
}

impl Resolution {
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Resolution::P720 => (1280, 720),
            Resolution::P1080 => (1920, 1080),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Resolution::P720 => "720p",
            Resolution::P1080 => "1080p",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    Compact,
    #[default]
    Balanced,
    High,
}

impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Quality::Compact => "compact",
            Quality::Balanced => "balanced",
            Quality::High => "high",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum PipCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl PipCorner {
    pub fn label(self) -> &'static str {
        match self {
            PipCorner::TopLeft => "top-left",
            PipCorner::TopRight => "top-right",
            PipCorner::BottomLeft => "bottom-left",
            PipCorner::BottomRight => "bottom-right",
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("Choose a screen or a camera before recording.")]
    NoVideoSource,
    #[error("The selected display is not available.")]
    UnknownScreen,
    #[error("Camera '{0}' is not a valid device id.")]
    InvalidCamera(String),
    #[error("Microphone '{0}' is not a valid device id.")]
    InvalidMicrophone(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_requires_a_video_source_unless_demo_with_sources() {
        let mut config = RecordingConfig::default();
        config.screen_source = None;
        assert_eq!(config.validate(), Err(ConfigError::NoVideoSource));

        config.screen_source = Some(String::new());
        assert_eq!(config.validate(), Err(ConfigError::UnknownScreen));
        config.screen_source = Some("display-1".into());
        assert!(config.validate().is_ok());

        config.camera_source = Some("0".into());
        assert!(config.validate().is_ok());

        config.use_demo = true;
        config.camera_source = Some("primary".into());
        assert!(config.validate().is_ok());
    }

    #[test]
    fn json_contract_uses_camel_case_and_readable_resolution() {
        let config = RecordingConfig::default();
        let value = serde_json::to_value(&config).unwrap();
        assert_eq!(value["screenSource"], "display");
        assert_eq!(value["resolution"], "1080p");
        assert_eq!(value["pipCorner"], "bottomRight");
        assert_eq!(value["quality"], "balanced");
        let back: RecordingConfig = serde_json::from_value(value).unwrap();
        assert_eq!(back, config);
    }
}
