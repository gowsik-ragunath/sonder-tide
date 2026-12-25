use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::mpsc::UnboundedSender;

use sonder_core::service::Recorder;

use crate::server::ServerInfo;

/// One queued transcription job: recording id and optional spoken language.
pub type TranscriptionJob = (String, Option<String>);

pub struct AppState {
    pub recorder: Arc<Recorder>,
    pub server: ServerInfo,
    /// Recording ids with a transcription job currently queued or running.
    pub transcribing: Arc<Mutex<HashSet<String>>>,
    /// FIFO queue consumed by the single background transcription worker.
    pub transcription_tx: UnboundedSender<TranscriptionJob>,
}
