//! Final-only transcription helpers and WebVTT generation.
//!
//! A single whisper.cpp pass runs over the finished audio track. There is no
//! streaming or provisional path in v1, which keeps caption timestamps honest
//! and keeps the recording pipeline free of CPU contention from speech models.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::media::ToolPaths;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSegment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub language: Option<String>,
    pub model: Option<String>,
    pub segments: Vec<TranscriptSegment>,
    pub text: String,
}

impl Transcript {
    pub fn from_segments(
        segments: Vec<TranscriptSegment>,
        language: Option<String>,
        model: Option<String>,
    ) -> Self {
        let text = segments
            .iter()
            .map(|segment| segment.text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            language,
            model,
            segments,
            text,
        }
    }
}

/// Render a clean WebVTT file. Cue identifiers are stable indexes, and the
/// timestamp formatting is accepted by browsers, mpv, VLC, and FFmpeg.
pub fn transcript_to_vtt(transcript: &Transcript) -> String {
    let mut out = String::from("WEBVTT\n\n");
    let mut cue = 1usize;
    for segment in &transcript.segments {
        let text = segment.text.trim();
        if text.is_empty() {
            continue;
        }
        let start = segment.start_ms.max(0);
        let end = segment.end_ms.max(start + 1);
        out.push_str(&format!("{}\n", cue));
        out.push_str(&format!(
            "{} --> {}\n",
            vtt_timestamp(start),
            vtt_timestamp(end)
        ));
        out.push_str(text);
        out.push_str("\n\n");
        cue += 1;
    }
    out
}

pub fn vtt_timestamp(ms: i64) -> String {
    let ms = ms.max(0);
    let hours = ms / 3_600_000;
    let minutes = (ms % 3_600_000) / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// Parse the JSON emitted by `whisper-cli -oj` (and tolerate the fuller `-ojf`
/// variant). Both use an array under `transcription` with ms offsets.
pub fn parse_whisper_json(value: &Value, model_name: Option<String>) -> Result<Transcript> {
    let language = value
        .get("result")
        .and_then(|result| result.get("language"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let items = value
        .get("transcription")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("whisper JSON has no 'transcription' array"))?;

    let mut segments = Vec::new();
    for item in items {
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        let offsets = item.get("offsets");
        let start_ms = offsets
            .and_then(|o| o.get("from"))
            .and_then(Value::as_i64)
            .or_else(|| {
                item.get("timestamps")
                    .and_then(|t| t.get("from"))
                    .and_then(Value::as_str)
                    .and_then(parse_whisper_timestamp)
            })
            .unwrap_or(0);
        let end_ms = offsets
            .and_then(|o| o.get("to"))
            .and_then(Value::as_i64)
            .or_else(|| {
                item.get("timestamps")
                    .and_then(|t| t.get("to"))
                    .and_then(Value::as_str)
                    .and_then(parse_whisper_timestamp)
            })
            .unwrap_or(start_ms + 1);
        segments.push(TranscriptSegment {
            start_ms: start_ms.max(0),
            end_ms: end_ms.max(start_ms + 1),
            text,
        });
    }

    if segments.is_empty() {
        bail!("whisper produced an empty transcript");
    }
    Ok(Transcript::from_segments(segments, language, model_name))
}

fn parse_whisper_timestamp(value: &str) -> Option<i64> {
    let value = value.trim().replace(',', ".");
    let mut parts = value.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3_600_000 + minutes * 60_000 + (seconds * 1000.0).round() as i64)
}

/// Run whisper.cpp once over a prepared 16 kHz WAV and return the parsed
/// transcript. `out_prefix` is a path prefix without extension.
pub fn run_whisper(
    tools: &ToolPaths,
    wav: &Path,
    out_prefix: &Path,
    language: Option<&str>,
    threads: usize,
) -> Result<Transcript> {
    let whisper = tools.whisper_bin.as_ref().ok_or_else(|| {
        anyhow!(
            "Transcription tools are not installed yet. Run scripts/setup-whisper.sh, then retry transcription."
        )
    })?;
    let model = tools.whisper_model.as_ref().ok_or_else(|| {
        anyhow!(
            "No whisper model is installed yet. Run scripts/setup-whisper.sh, then retry transcription."
        )
    })?;
    if !whisper.is_file() {
        bail!("whisper.cpp binary not found at {}", whisper.display());
    }
    if !model.is_file() {
        bail!("whisper model not found at {}", model.display());
    }
    if !wav.is_file() {
        bail!("audio file for transcription is missing");
    }

    let language = language
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("auto"))
        .unwrap_or("auto");
    let threads = threads.clamp(1, 16).to_string();
    let prefix = out_prefix.to_string_lossy().to_string();
    let output = Command::new(whisper)
        .args([
            "-m",
            &model.to_string_lossy(),
            "-f",
            &wav.to_string_lossy(),
            "-l",
            language,
            "-t",
            &threads,
            // Greedy decoding is noticeably faster than the default beam search
            // and keeps captions accurate enough for single-speaker takes.
            "-bs",
            "1",
            "-bo",
            "1",
            "-oj",
            "-of",
            &prefix,
            "-np",
        ])
        .current_dir(out_prefix.parent().unwrap_or_else(|| Path::new(".")))
        .output()
        .with_context(|| format!("start whisper.cpp ({})", whisper.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let tail = format!("{stderr}\n{stdout}");
        let tail: Vec<&str> = tail
            .lines()
            .filter(|l| !l.trim().is_empty())
            .rev()
            .take(6)
            .collect();
        let tail = tail.into_iter().rev().collect::<Vec<_>>().join(" | ");
        bail!("whisper.cpp failed with status {}: {}", output.status, tail);
    }

    let json_path = PathBuf::from(format!("{prefix}.json"));
    let raw = fs::read_to_string(&json_path)
        .with_context(|| format!("read whisper output {}", json_path.display()))?;
    let value: Value = serde_json::from_str(&raw).context("parse whisper JSON")?;
    let model_name = model.file_name().map(|name| {
        name.to_string_lossy()
            .replace("ggml-", "")
            .replace(".bin", "")
    });
    parse_whisper_json(&value, model_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vtt_timestamps_are_zero_padded() {
        assert_eq!(vtt_timestamp(0), "00:00:00.000");
        assert_eq!(vtt_timestamp(3_723_045), "01:02:03.045");
    }

    #[test]
    fn vtt_output_skips_empty_segments_and_preserves_order() {
        let transcript = Transcript::from_segments(
            vec![
                TranscriptSegment {
                    start_ms: 0,
                    end_ms: 1200,
                    text: "  Hello there. ".into(),
                },
                TranscriptSegment {
                    start_ms: 1200,
                    end_ms: 1500,
                    text: "   ".into(),
                },
                TranscriptSegment {
                    start_ms: 1500,
                    end_ms: 3200,
                    text: "This is Sonder Tide.".into(),
                },
            ],
            Some("en".into()),
            None,
        );
        let vtt = transcript_to_vtt(&transcript);
        assert!(vtt.starts_with("WEBVTT\n\n1\n00:00:00.000 --> 00:00:01.200\nHello there.\n\n"));
        assert!(vtt.contains("2\n00:00:01.500 --> 00:00:03.200\nThis is Sonder Tide.\n\n"));
        assert!(!vtt.contains("\n\n\n\n"));
        assert_eq!(transcript.text, "Hello there. This is Sonder Tide.");
    }

    #[test]
    fn parses_whisper_json_with_offsets() {
        let value: Value = serde_json::from_str(
            r#"{
              "result": {"language": "en"},
              "transcription": [
                {"offsets": {"from": 0, "to": 2560}, "text": " Welcome to the build."},
                {"offsets": {"from": 2560, "to": 5000}, "text": " Let's get started."}
              ]
            }"#,
        )
        .unwrap();
        let transcript = parse_whisper_json(&value, Some("base".into())).unwrap();
        assert_eq!(transcript.segments.len(), 2);
        assert_eq!(transcript.segments[0].end_ms, 2560);
        assert_eq!(transcript.segments[1].start_ms, 2560);
        assert_eq!(transcript.language.as_deref(), Some("en"));
        assert_eq!(transcript.text, "Welcome to the build. Let's get started.");
    }

    #[test]
    fn parses_timestamp_fallback() {
        let value: Value = serde_json::from_str(
            r#"{"transcription": [{"timestamps": {"from": "00:00:01,250", "to": "00:00:03,500"}, "text": "Hi"}]}"#,
        )
        .unwrap();
        let transcript = parse_whisper_json(&value, None).unwrap();
        assert_eq!(transcript.segments[0].start_ms, 1250);
        assert_eq!(transcript.segments[0].end_ms, 3500);
    }
}
