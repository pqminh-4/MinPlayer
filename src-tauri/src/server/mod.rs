use crate::db::Database;
use crate::media::ffmpeg::FfmpegToolkit;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::Semaphore;
use tokio_util::io::ReaderStream;
use tower_http::cors::{Any, CorsLayer};

#[derive(Clone)]
pub struct MediaServerState {
    pub db: Database,
    pub ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    pub cache_dir: PathBuf,
    pub token: String,
    pub base_url: Arc<RwLock<String>>,
    pub storyboard_inflight: Arc<Mutex<HashSet<String>>>,
    pub storyboard_sem: Arc<Semaphore>,
}

#[derive(Deserialize)]
struct AuthQuery {
    token: Option<String>,
}

#[derive(Deserialize)]
struct TranscodeQuery {
    token: Option<String>,
    t: Option<f64>,
    audio: Option<usize>,
}

#[derive(Deserialize)]
struct ProxyQuery {
    token: Option<String>,
    url: String,
}

fn check_token(state: &MediaServerState, headers: &HeaderMap, query_token: Option<&str>) -> bool {
    if let Some(qt) = query_token {
        if qt == state.token {
            return true;
        }
    }
    if let Some(ht) = headers.get("x-minplayer-token").and_then(|v| v.to_str().ok()) {
        if ht == state.token {
            return true;
        }
    }
    false
}

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "opus" => "audio/opus",
        "m4a" | "aac" => "audio/mp4",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "vtt" => "text/vtt; charset=utf-8",
        "srt" | "ass" | "ssa" | "lrc" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn parse_byte_range(range_header: &str, file_size: u64) -> Option<(u64, u64)> {
    let trimmed = range_header.strip_prefix("bytes=")?;
    let first = trimmed.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;

    if start_s.is_empty() {
        // Suffix range: bytes=-500
        let suffix: u64 = end_s.parse().ok()?;
        let start = file_size.saturating_sub(suffix);
        return Some((start, file_size.saturating_sub(1)));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= file_size {
        return None;
    }
    let end = if end_s.is_empty() {
        file_size.saturating_sub(1)
    } else {
        end_s.parse::<u64>().ok()?.min(file_size.saturating_sub(1))
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

async fn handle_direct_stream(
    State(state): State<MediaServerState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Media not found").into_response(),
    };
    let Some(fp) = item.file_path else {
        return (StatusCode::BAD_REQUEST, "No local file path").into_response();
    };
    let path = PathBuf::from(&fp);
    let mut file = match File::open(&path).await {
        Ok(f) => f,
        Err(_) => return (StatusCode::NOT_FOUND, "File missing on disk").into_response(),
    };
    let Ok(meta) = file.metadata().await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Metadata error").into_response();
    };
    let file_size = meta.len();
    let mime = mime_for_path(&path);

    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_byte_range(range_val, file_size) {
            let chunk_len = end - start + 1;
            if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                return (StatusCode::INTERNAL_SERVER_ERROR, "Seek failed").into_response();
            }
            let stream = ReaderStream::with_capacity(file.take(chunk_len), 64 * 1024);
            let mut resp = Response::new(Body::from_stream(stream));
            *resp.status_mut() = StatusCode::PARTIAL_CONTENT;
            let h = resp.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            h.insert(header::CONTENT_LENGTH, HeaderValue::from(chunk_len));
            if let Ok(cr) = HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}")) {
                h.insert(header::CONTENT_RANGE, cr);
            }
            return resp;
        }
        return (StatusCode::RANGE_NOT_SATISFIABLE, "Invalid byte range").into_response();
    }

    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    let mut resp = Response::new(Body::from_stream(stream));
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(file_size));
    resp
}

async fn handle_transcode_stream(
    State(state): State<MediaServerState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<TranscodeQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Media not found").into_response(),
    };
    let Some(fp) = item.file_path else {
        return (StatusCode::BAD_REQUEST, "No local file path").into_response();
    };
    let is_audio = item.media_type == "audio";
    let start_sec = q.t.unwrap_or(0.0).max(0.0);

    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    if !ffmpeg.available {
        return (StatusCode::SERVICE_UNAVAILABLE, "FFmpeg unavailable").into_response();
    }

    let mut child = match ffmpeg.spawn_transcode_child(
        Path::new(&fp),
        is_audio,
        start_sec,
        q.audio,
        item.video_codec.as_deref(),
    ) {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };

    let Some(stdout) = child.stdout.take() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "No stdout pipe").into_response();
    };

    // Keep child alive while stream is active; drop kills ffmpeg cleanly
    let reader_stream = ReaderStream::with_capacity(stdout, 64 * 1024);
    let guarded = futures_util::stream::unfold((reader_stream, child), |(mut rs, ch)| async move {
        use futures_util::StreamExt;
        match rs.next().await {
            Some(item) => Some((item, (rs, ch))),
            None => None,
        }
    });

    let mut resp = Response::new(Body::from_stream(guarded));
    let mime = if is_audio { "audio/aac" } else { "video/mp4" };
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn handle_artwork(
    State(state): State<MediaServerState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Not found").into_response(),
    };
    let Some(art) = item.artwork_path else {
        return (StatusCode::NOT_FOUND, "No artwork").into_response();
    };
    let path = PathBuf::from(&art);
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mut resp = Response::new(Body::from(bytes));
            resp.headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime_for_path(&path)));
            resp.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
            resp
        }
        Err(_) => (StatusCode::NOT_FOUND, "Artwork missing").into_response(),
    }
}

async fn handle_subtitle(
    State(state): State<MediaServerState>,
    AxumPath((id, track_idx)): AxumPath<(String, usize)>,
    Query(q): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Not found").into_response(),
    };
    let Some(sub) = item.subtitle_tracks.iter().find(|t| t.index == track_idx) else {
        return (StatusCode::NOT_FOUND, "Subtitle track not found").into_response();
    };

    if let Some(ref ext_path) = sub.external_path {
        return match tokio::fs::read_to_string(ext_path).await {
            Ok(content) => (
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                content,
            )
                .into_response(),
            Err(_) => (StatusCode::NOT_FOUND, "External subtitle missing").into_response(),
        };
    }

    let Some(fp) = item.file_path else {
        return (StatusCode::BAD_REQUEST, "No source file").into_response();
    };
    let out_vtt = state
        .cache_dir
        .join("subtitles")
        .join(format!("{}_{}.vtt", id, sub.stream_index));
    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    let stream_idx = sub.stream_index;

    let res = tokio::task::spawn_blocking(move || {
        ffmpeg.extract_embedded_subtitle(Path::new(&fp), stream_idx, &out_vtt)
    })
    .await;

    match res {
        Ok(Ok(vtt)) => (
            [(header::CONTENT_TYPE, "text/vtt; charset=utf-8")],
            vtt,
        )
            .into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn handle_storyboard_meta(
    State(state): State<MediaServerState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Not found").into_response(),
    };
    let Some(fp) = item.file_path else {
        return (StatusCode::BAD_REQUEST, "Local video required").into_response();
    };

    // Deduplicate concurrent storyboard requests for the same media_id
    {
        let mut inflight = state.storyboard_inflight.lock().unwrap();
        if !inflight.insert(id.clone()) {
            return (StatusCode::ACCEPTED, "Storyboard already generating").into_response();
        }
    }
    let _permit = match state.storyboard_sem.clone().acquire_owned().await {
        Ok(p) => p,
        Err(_) => {
            state.storyboard_inflight.lock().unwrap().remove(&id);
            return (StatusCode::SERVICE_UNAVAILABLE, "Storyboard busy").into_response();
        }
    };

    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    let cache_dir = state.cache_dir.clone();
    let base_url = state.base_url.read().unwrap().clone();
    let token = state.token.clone();
    let duration_ms = item.duration_ms;
    let id_for_task = id.clone();

    let res = tokio::task::spawn_blocking(move || {
        ffmpeg.generate_storyboard(
            Path::new(&fp),
            &id_for_task,
            &cache_dir,
            duration_ms,
            &base_url,
            &token,
        )
    })
    .await;

    state.storyboard_inflight.lock().unwrap().remove(&id);

    match res {
        Ok(Ok(info)) => Json(info).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn handle_storyboard_img(
    State(state): State<MediaServerState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<AuthQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let path = FfmpegToolkit::storyboard_file_path(&state.cache_dir, &id);
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mut resp = Response::new(Body::from(bytes));
            resp.headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
            resp.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
            resp
        }
        Err(_) => (StatusCode::NOT_FOUND, "Storyboard missing").into_response(),
    }
}

async fn handle_stream_proxy(
    State(state): State<MediaServerState>,
    Query(q): Query<ProxyQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    if !(q.url.starts_with("http://") || q.url.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "Only HTTP(S) URLs supported").into_response();
    }
    let client = match reqwest::Client::builder()
        .user_agent("MinPlayer/1.0")
        .build()
    {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let mut req = client.get(&q.url);
    if let Some(r) = headers.get(header::RANGE) {
        req = req.header(header::RANGE, r);
    }
    match req.send().await {
        Ok(upstream) => {
            let status = StatusCode::from_u16(upstream.status().as_u16())
                .unwrap_or(StatusCode::OK);
            let ct = upstream
                .headers()
                .get(header::CONTENT_TYPE)
                .cloned()
                .unwrap_or_else(|| HeaderValue::from_static("application/octet-stream"));
            let stream = upstream.bytes_stream();
            let mut resp = Response::new(Body::from_stream(stream));
            *resp.status_mut() = status;
            resp.headers_mut().insert(header::CONTENT_TYPE, ct);
            resp
        }
        Err(e) => (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    }
}

pub async fn start_media_server(state: MediaServerState) -> Result<String, String> {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/api/media/stream/{id}", get(handle_direct_stream))
        .route("/api/media/transcode/{id}", get(handle_transcode_stream))
        .route("/api/media/artwork/{id}", get(handle_artwork))
        .route("/api/media/subtitle/{id}/{track}", get(handle_subtitle))
        .route("/api/media/storyboard/{id}", get(handle_storyboard_meta))
        .route("/api/media/storyboard-img/{id}", get(handle_storyboard_img))
        .route("/api/proxy", get(handle_stream_proxy))
        .layer(cors)
        .with_state(state.clone());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind media server: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    *state.base_url.write().unwrap() = base_url.clone();

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    Ok(base_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_byte_range() {
        assert_eq!(parse_byte_range("bytes=0-1023", 5000), Some((0, 1023)));
        assert_eq!(parse_byte_range("bytes=1000-", 5000), Some((1000, 4999)));
        assert_eq!(parse_byte_range("bytes=-500", 5000), Some((4500, 4999)));
        assert_eq!(parse_byte_range("bytes=6000-7000", 5000), None);
    }
}
