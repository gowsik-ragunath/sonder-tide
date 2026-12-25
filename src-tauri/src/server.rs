//! Loopback HTTP and WebSocket server.
//!
//! One token-protected server on 127.0.0.1 provides:
//! - `GET /preview/:session` (WebSocket): binary JPEG frames from the engine
//! - `GET /media/:recording/:asset`: Range-capable playback of final assets
//!
//! Binding loopback only and requiring a random per-run token keeps local
//! recordings away from other machines and casual local requests.

use std::path::Path as FsPath;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_ORIGIN, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_TYPE, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rand::RngCore;
use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
use tokio::sync::broadcast;
use tokio_util::io::ReaderStream;

use sonder_core::engine::PreviewFrame;
use sonder_core::service::Recorder;

#[derive(Clone)]
struct ServerState {
    recorder: Arc<Recorder>,
    token: Arc<String>,
    preview_tx: broadcast::Sender<PreviewFrame>,
}

#[derive(Clone, Debug)]
pub struct ServerInfo {
    pub port: u16,
    pub token: String,
}

impl ServerInfo {
    pub fn preview_url(&self, session_id: &str) -> String {
        format!(
            "ws://127.0.0.1:{}/preview/{}?token={}",
            self.port, session_id, self.token
        )
    }

    pub fn media_url(&self, recording_id: &str, asset: &str) -> String {
        format!(
            "http://127.0.0.1:{}/media/{}/{}?token={}",
            self.port, recording_id, asset, self.token
        )
    }
}

pub async fn start(
    recorder: Arc<Recorder>,
    preview_tx: broadcast::Sender<PreviewFrame>,
) -> anyhow::Result<ServerInfo> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    let token = random_token();
    let state = ServerState {
        recorder,
        token: Arc::new(token.clone()),
        preview_tx,
    };
    let router = Router::new()
        .route("/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/preview/{session_id}", get(preview_ws))
        .route("/media/{id}/{asset}", get(media))
        .with_state(state);
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            eprintln!("[sonder] local media server stopped: {error}");
        }
    });
    Ok(ServerInfo { port, token })
}

fn random_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

async fn preview_ws(
    ws: WebSocketUpgrade,
    State(state): State<ServerState>,
    Path(session_id): Path<String>,
    Query(query): Query<TokenQuery>,
) -> Response {
    if query.token.as_deref() != Some(state.token.as_str()) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    ws.on_upgrade(move |socket| preview_socket(socket, state, session_id))
}

async fn preview_socket(mut socket: WebSocket, state: ServerState, session_id: String) {
    let mut rx = state.preview_tx.subscribe();
    loop {
        tokio::select! {
            frame = rx.recv() => {
                match frame {
                    Ok(frame) if frame.session_id == session_id => {
                        if socket.send(Message::Binary(frame.jpeg.into())).await.is_err() {
                            break;
                        }
                    }
                    Ok(_) => continue,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

async fn media(
    State(state): State<ServerState>,
    Path((id, asset)): Path<(String, String)>,
    Query(query): Query<TokenQuery>,
    headers: HeaderMap,
) -> Response {
    if query.token.as_deref() != Some(state.token.as_str()) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let Some(path) = state.recorder.asset_path(&id, &asset) else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };
    serve_file(&path, &headers).await
}

async fn serve_file(path: &FsPath, headers: &HeaderMap) -> Response {
    let Ok(metadata) = tokio::fs::metadata(path).await else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };
    let total = metadata.len();
    let content_type = content_type_for(path);

    if total == 0 {
        let mut response = Response::new(Body::empty());
        response
            .headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
        response
            .headers_mut()
            .insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        return response;
    }

    let range_header = headers.get(RANGE).and_then(|value| value.to_str().ok());
    let parsed = match range_header {
        Some(value) => match parse_range(value, total) {
            Some(range) => Some(range),
            None => {
                let mut response = Response::new(Body::empty());
                *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                response.headers_mut().insert(
                    CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes */{total}")).unwrap(),
                );
                return response;
            }
        },
        None => None,
    };

    let (start, end, status) = match parsed {
        Some((start, end)) => (start, end, StatusCode::PARTIAL_CONTENT),
        None => (0, total - 1, StatusCode::OK),
    };
    let length = end.saturating_sub(start) + 1;

    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Could not open media").into_response();
    };
    if file.seek(SeekFrom::Start(start)).await.is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Could not seek media").into_response();
    }
    let stream = ReaderStream::with_capacity(file.take(length), 64 * 1024);
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = status;

    let response_headers = response.headers_mut();
    response_headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    response_headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
    response_headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response_headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    if status == StatusCode::PARTIAL_CONTENT {
        if let Ok(value) = HeaderValue::from_str(&format!("bytes {start}-{end}/{total}")) {
            response_headers.insert(CONTENT_RANGE, value);
        }
    }
    response
}

fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    // Only a single range is needed for media elements. Multi-range requests
    // fall back to a normal 200 response by returning None is not correct
    // (that would look like a bad range), so treat comma lists as unsupported.
    if spec.contains(',') {
        return None;
    }
    let (start_str, end_str) = spec.split_once('-')?;
    if start_str.trim().is_empty() {
        let suffix: u64 = end_str.trim().parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        Some((start, total - 1))
    } else {
        let start: u64 = start_str.trim().parse().ok()?;
        if start >= total {
            return None;
        }
        let end = if end_str.trim().is_empty() {
            total - 1
        } else {
            end_str.trim().parse::<u64>().ok()?.min(total - 1)
        };
        if end < start {
            return None;
        }
        Some((start, end))
    }
}

fn content_type_for(path: &FsPath) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("mp4") => "video/mp4",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("vtt") => "text/vtt; charset=utf-8",
        Some("json") | Some("jsonl") => "application/json; charset=utf-8",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_closed_open_and_suffix_ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=100-", 1000), Some((100, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
    }

    #[test]
    fn rejects_unsatisfiable_and_multi_ranges() {
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=50-10", 1000), None);
        assert_eq!(parse_range("bytes=0-10,20-30", 1000), None);
        assert_eq!(parse_range("items=0-10", 1000), None);
    }
}
