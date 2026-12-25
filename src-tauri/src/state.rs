use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;

use sonder_core::service::Recorder;

use crate::server::ServerInfo;

pub struct AppState {
    pub recorder: Arc<Recorder>,
    pub server: ServerInfo,
    /// Recording ids with a transcription job currently queued or running.
    pub transcribing: Arc<Mutex<HashSet<String>>>,
}
