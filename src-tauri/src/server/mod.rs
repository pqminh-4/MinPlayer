use crate::db::Database;
use crate::media::decode_text_bytes;
use crate::media::ffmpeg::FfmpegToolkit;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::Semaphore;
use tokio_util::io::ReaderStream;
use tower_http::cors::{AllowOrigin, CorsLayer};

const MAX_ARTWORK_STREAM_BYTES: u64 = 15 * 1024 * 1024; // 15 MB safety cap

/// Custom DNS resolver that validates every resolved IP right at dial time,
/// preventing TOCTOU DNS Rebinding attacks on `/api/proxy` (including redirect hops).
struct SsrfSafeResolver;

impl Resolve for SsrfSafeResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let host_low = host.trim_matches(['[', ']']).to_lowercase();
            if host_low.is_empty()
                || host_low == "localhost"
                || host_low.ends_with(".localhost")
                || host_low.ends_with(".local")
            {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Blocked private/local proxy destination",
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host_low.as_str(), 0))
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?
                .collect();
            if resolved.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::AddrNotAvailable,
                    "No IP address resolved for host",
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            for sock in &resolved {
                if is_forbidden_ip(sock.ip()) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "Blocked proxy target resolving to private/local IP",
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
            }
            let addrs: Addrs = Box::new(resolved.into_iter());
            Ok(addrs)
        })
    }
}

pub type StoryboardCancelSlot = Arc<Mutex<Option<(String, Arc<AtomicBool>)>>>;

#[derive(Clone)]
pub struct MediaServerState {
    pub db: Database,
    pub ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    pub cache_dir: PathBuf,
    pub token: String,
    pub base_url: Arc<RwLock<String>>,
    pub storyboard_inflight: Arc<Mutex<HashSet<String>>>,
    pub storyboard_active_cancel: StoryboardCancelSlot,
    pub storyboard_sem: Arc<Semaphore>,
    pub http_client: reqwest::Client,
}

impl MediaServerState {
    pub fn build_proxy_client() -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent(concat!("MinPlayer/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(10))
            // DNS-pinned SSRF validation at dial time (zero TOCTOU DNS rebinding)
            .dns_resolver(Arc::new(SsrfSafeResolver))
            // Redirects are handled manually so every hop scheme/host is validated too
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("failed to build shared reqwest client")
    }
}

struct InflightGuard {
    set: Arc<Mutex<HashSet<String>>>,
    key: String,
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        let mut guard = self.set.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&self.key);
    }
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
    kf: Option<u8>,
}

#[derive(Deserialize)]
struct SeekAnchorQuery {
    token: Option<String>,
    t: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SeekAnchorResponse {
    requested_sec: f64,
    actual_start_sec: f64,
}

#[derive(Deserialize)]
struct ProxyQuery {
    token: Option<String>,
    url: String,
}

fn check_token(state: &MediaServerState, headers: &HeaderMap, query_token: Option<&str>) -> bool {
    let expected = state.token.as_bytes();
    let ct_eq = |candidate: &str| -> bool {
        let cand = candidate.as_bytes();
        if cand.len() != expected.len() {
            return false;
        }
        let mut diff = 0u8;
        for (&a, &b) in cand.iter().zip(expected.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    };
    if let Some(qt) = query_token {
        if ct_eq(qt) {
            return true;
        }
    }
    if let Some(ht) = headers.get("x-minplayer-token").and_then(|v| v.to_str().ok()) {
        if ct_eq(ht) {
            return true;
        }
    }
    false
}

pub fn is_safe_media_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_v4(v4),
        IpAddr::V6(v6) => is_forbidden_v6(v6),
    }
}

fn is_forbidden_v4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_documentation()
        // "This network" 0.0.0.0/8
        || octets[0] == 0
        // Carrier-grade NAT 100.64.0.0/10
        || (octets[0] == 100 && (octets[1] & 0b1100_0000) == 64)
        // Benchmarking 198.18.0.0/15
        || (octets[0] == 198 && (octets[1] & 0xfe) == 18)
        // Reserved / Class E 240.0.0.0/4
        || octets[0] >= 240
}

fn is_forbidden_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_forbidden_v4(v4);
    }
    let segs = ip.segments();
    // NAT64 well-known prefix 64:ff9b::/96 (embedded IPv4 in last 32 bits)
    if segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2..6] == [0, 0, 0, 0] {
        return true;
    }
    // Deprecated IPv4-compatible ::/96
    if segs[0..6] == [0, 0, 0, 0, 0, 0] {
        return true;
    }
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique local fc00::/7
        || (segs[0] & 0xfe00) == 0xfc00
        // Link-local fe80::/10
        || (segs[0] & 0xffc0) == 0xfe80
        // Deprecated site-local fec0::/10
        || (segs[0] & 0xffc0) == 0xfec0
}

async fn validate_proxy_url(raw_url: &str) -> Result<reqwest::Url, String> {
    let parsed = reqwest::Url::parse(raw_url).map_err(|e| format!("URL không hợp lệ: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only HTTP(S) URLs supported".into());
    }
    let Some(host) = parsed.host_str() else {
        return Err("URL missing host".into());
    };
    let host_low = host.trim_matches(['[', ']']).to_lowercase();
    if host_low.is_empty()
        || host_low == "localhost"
        || host_low.ends_with(".localhost")
        || host_low.ends_with(".local")
    {
        return Err("Blocked private/local proxy destination".into());
    }

    if let Ok(ip) = host_low.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err("Blocked private/loopback IP destination".into());
        }
        return Ok(parsed);
    }

    let port = parsed.port_or_known_default().unwrap_or(80);
    let resolved = tokio::net::lookup_host((host_low.as_str(), port))
        .await
        .map_err(|e| format!("DNS resolution failed: {e}"))?;

    let mut any_addr = false;
    for sock in resolved {
        any_addr = true;
        if is_forbidden_ip(sock.ip()) {
            return Err("Blocked proxy target resolving to private/local IP".into());
        }
    }
    if !any_addr {
        return Err("No IP address resolved for host".into());
    }
    Ok(parsed)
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
    if file_size == 0 {
        return None;
    }
    let trimmed = range_header.strip_prefix("bytes=")?;
    let first = trimmed.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;

    if start_s.is_empty() {
        // Suffix range: bytes=-500 (bytes=-0 is unsatisfiable per RFC 9110)
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = file_size.saturating_sub(suffix);
        return Some((start, file_size - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= file_size {
        return None;
    }
    let end = if end_s.is_empty() {
        file_size - 1
    } else {
        end_s.parse::<u64>().ok()?.min(file_size - 1)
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
        let mut resp = (StatusCode::RANGE_NOT_SATISFIABLE, "Invalid byte range").into_response();
        if let Ok(cr) = HeaderValue::from_str(&format!("bytes */{file_size}")) {
            resp.headers_mut().insert(header::CONTENT_RANGE, cr);
        }
        return resp;
    }

    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    let mut resp = Response::new(Body::from_stream(stream));
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(file_size));
    resp
}

async fn handle_seek_anchor(
    State(state): State<MediaServerState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<SeekAnchorQuery>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&state, &headers, q.token.as_deref()) {
        return (StatusCode::UNAUTHORIZED, "Invalid token").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Media not found").into_response(),
    };
    let requested = q.t.unwrap_or(0.0).max(0.0);
    let Some(fp) = item.file_path else {
        return Json(SeekAnchorResponse {
            requested_sec: requested,
            actual_start_sec: requested,
        })
        .into_response();
    };
    let is_audio = item.media_type == "audio";
    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    let can_copy = !is_audio
        && FfmpegToolkit::can_stream_copy_video(
            item.video_codec.as_deref(),
            item.video_pix_fmt.as_deref(),
        );

    if !can_copy || requested <= 0.1 || !ffmpeg.available {
        return Json(SeekAnchorResponse {
            requested_sec: requested,
            actual_start_sec: requested,
        })
        .into_response();
    }

    let actual = tokio::task::spawn_blocking(move || {
        ffmpeg
            .probe_keyframe_before(Path::new(&fp), requested)
            .unwrap_or(requested)
    })
    .await
    .unwrap_or(requested);

    Json(SeekAnchorResponse {
        requested_sec: requested,
        actual_start_sec: actual,
    })
    .into_response()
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
    let requested_start = q.t.unwrap_or(0.0).max(0.0);

    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    if !ffmpeg.available {
        return (StatusCode::SERVICE_UNAVAILABLE, "FFmpeg unavailable").into_response();
    }

    let can_copy_v = !is_audio
        && FfmpegToolkit::can_stream_copy_video(
            item.video_codec.as_deref(),
            item.video_pix_fmt.as_deref(),
        );

    // Server-side safety net: always align mid-GOP seeks on stream-copied video to the exact preceding
    // keyframe unless the caller already passed a keyframe-probed timestamp (`kf=1`).
    let actual_start_sec = if can_copy_v && requested_start > 0.1 && q.kf != Some(1) {
        let ff_clone = ffmpeg.clone();
        let fp_clone = fp.clone();
        tokio::task::spawn_blocking(move || {
            ff_clone
                .probe_keyframe_before(Path::new(&fp_clone), requested_start)
                .unwrap_or(requested_start)
        })
        .await
        .unwrap_or(requested_start)
    } else {
        requested_start
    };

    // Resolve the exact selected audio track's codec & channel count for safe audio stream-copying
    let selected_audio = q
        .audio
        .and_then(|idx| item.audio_tracks.iter().find(|tr| tr.index == idx))
        .or_else(|| item.audio_tracks.first());
    let selected_audio_codec = selected_audio
        .map(|tr| tr.codec.as_str())
        .or(item.audio_codec.as_deref());
    let selected_audio_channels = selected_audio
        .and_then(|tr| tr.channels)
        .or(item.channels);

    let mut child = match ffmpeg.spawn_transcode_child(
        Path::new(&fp),
        is_audio,
        actual_start_sec,
        q.audio,
        item.video_codec.as_deref(),
        item.video_pix_fmt.as_deref(),
        selected_audio_codec,
        selected_audio_channels,
        item.container.as_deref(),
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
        rs.next().await.map(|item| (item, (rs, ch)))
    });

    let mut resp = Response::new(Body::from_stream(guarded));
    let mime = if is_audio { "audio/aac" } else { "video/mp4" };
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(val) = HeaderValue::from_str(&format!("{:.3}", actual_start_sec)) {
        resp.headers_mut()
            .insert(HeaderName::from_static("x-minplayer-actual-start"), val);
    }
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
    let file = match File::open(&path).await {
        Ok(f) => f,
        Err(_) => return (StatusCode::NOT_FOUND, "Artwork missing").into_response(),
    };
    let Ok(meta) = file.metadata().await else {
        return (StatusCode::NOT_FOUND, "Artwork missing").into_response();
    };
    if meta.len() > MAX_ARTWORK_STREAM_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, "Artwork exceeds size limit").into_response();
    }
    let stream = ReaderStream::with_capacity(file, 32 * 1024);
    let mut resp = Response::new(Body::from_stream(stream));
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime_for_path(&path)));
    resp.headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(meta.len()));
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
    resp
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
        return match tokio::fs::read(ext_path).await {
            Ok(bytes) => (
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                decode_text_bytes(&bytes),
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
    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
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
    if !is_safe_media_id(&id) {
        return (StatusCode::BAD_REQUEST, "Invalid media id").into_response();
    }
    let item = match state.db.get_media_by_id(&id) {
        Ok(Some(i)) => i,
        _ => return (StatusCode::NOT_FOUND, "Not found").into_response(),
    };
    let Some(fp) = item.file_path else {
        return (StatusCode::BAD_REQUEST, "Local video required").into_response();
    };

    // Deduplicate concurrent storyboard requests with an RAII guard so dropped Futures never leak the lock
    {
        let mut inflight = state
            .storyboard_inflight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !inflight.insert(id.clone()) {
            return (StatusCode::ACCEPTED, "Storyboard already generating").into_response();
        }
    }
    let _inflight_guard = InflightGuard {
        set: state.storyboard_inflight.clone(),
        key: id.clone(),
    };

    // Cancel any previous movie's in-flight storyboard generation so switching movies never wastes CPU
    let cancel_token = Arc::new(AtomicBool::new(false));
    {
        let mut active = state
            .storyboard_active_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((prev_id, prev_flag)) = active.as_ref() {
            if prev_id != &id {
                prev_flag.store(true, Ordering::Relaxed);
            }
        }
        *active = Some((id.clone(), cancel_token.clone()));
    }

    let _permit = match state.storyboard_sem.clone().acquire_owned().await {
        Ok(p) => p,
        Err(_) => {
            return (StatusCode::SERVICE_UNAVAILABLE, "Storyboard busy").into_response();
        }
    };

    if cancel_token.load(Ordering::Relaxed) {
        return (StatusCode::NO_CONTENT, "Cancelled").into_response();
    }

    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    let cache_dir = state.cache_dir.clone();
    let base_url = state.base_url.read().unwrap_or_else(|e| e.into_inner()).clone();
    let token = state.token.clone();
    let duration_ms = item.duration_ms;
    let id_for_task = id.clone();

    let res = tokio::task::spawn_blocking(move || {
        ffmpeg.generate_storyboard_cancellable(
            Path::new(&fp),
            &id_for_task,
            &cache_dir,
            duration_ms,
            &base_url,
            &token,
            Some(&cancel_token),
        )
    })
    .await;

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
    if !is_safe_media_id(&id) {
        return (StatusCode::BAD_REQUEST, "Invalid media id").into_response();
    }
    match state.db.get_media_by_id(&id) {
        Ok(Some(_)) => {}
        _ => return (StatusCode::NOT_FOUND, "Media not found").into_response(),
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
    let mut current_url = match validate_proxy_url(&q.url).await {
        Ok(u) => u,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };

    let range_hdr = headers.get(header::RANGE).cloned();
    let mut upstream_opt = None;

    // Follow up to 5 redirects manually, validating every redirect target against SSRF
    for _ in 0..=5 {
        let mut req = state.http_client.get(current_url.clone());
        if let Some(ref r) = range_hdr {
            req = req.header(header::RANGE, r);
        }
        match req.send().await {
            Ok(resp) => {
                if resp.status().is_redirection() {
                    if let Some(loc) = resp.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()) {
                        let next_url = match current_url.join(loc) {
                            Ok(u) => u,
                            Err(_) => return (StatusCode::BAD_GATEWAY, "Invalid redirect URL").into_response(),
                        };
                        match validate_proxy_url(next_url.as_str()).await {
                            Ok(valid) => {
                                current_url = valid;
                                continue;
                            }
                            Err(msg) => return (StatusCode::FORBIDDEN, msg).into_response(),
                        }
                    }
                }
                upstream_opt = Some(resp);
                break;
            }
            Err(e) => return (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
        }
    }

    let Some(upstream) = upstream_opt else {
        return (StatusCode::BAD_GATEWAY, "Too many redirects").into_response();
    };

    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::OK);
    let ct = upstream
        .headers()
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("application/octet-stream"));
    let cl = upstream.headers().get(header::CONTENT_LENGTH).cloned();
    let cr = upstream.headers().get(header::CONTENT_RANGE).cloned();
    let ar = upstream.headers().get(header::ACCEPT_RANGES).cloned();

    let stream = upstream.bytes_stream();
    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, ct);
    if let Some(v) = cl {
        h.insert(header::CONTENT_LENGTH, v);
    }
    if let Some(v) = cr {
        h.insert(header::CONTENT_RANGE, v);
    }
    if let Some(v) = ar {
        h.insert(header::ACCEPT_RANGES, v);
    }
    resp
}

pub async fn start_media_server(state: MediaServerState) -> Result<String, String> {
    let allowed_origins = [
        HeaderValue::from_static("http://tauri.localhost"),
        HeaderValue::from_static("https://tauri.localhost"),
        HeaderValue::from_static("tauri://localhost"),
        HeaderValue::from_static("http://localhost:1420"),
        HeaderValue::from_static("http://127.0.0.1:1420"),
    ];
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_origins))
        .allow_methods([Method::GET, Method::HEAD, Method::OPTIONS])
        .allow_headers([
            header::RANGE,
            header::CONTENT_TYPE,
            HeaderName::from_static("x-minplayer-token"),
        ])
        .expose_headers([HeaderName::from_static("x-minplayer-actual-start")]);

    let app = Router::new()
        .route("/api/media/stream/{id}", get(handle_direct_stream))
        .route("/api/media/seek-anchor/{id}", get(handle_seek_anchor))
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
    *state.base_url.write().unwrap_or_else(|e| e.into_inner()) = base_url.clone();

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
        // Zero-byte file and zero-length suffix edge cases (must never panic/underflow)
        assert_eq!(parse_byte_range("bytes=0-0", 0), None);
        assert_eq!(parse_byte_range("bytes=-500", 0), None);
        assert_eq!(parse_byte_range("bytes=-0", 5000), None);
        assert_eq!(parse_byte_range("bytes=500-100", 5000), None);
    }

    #[test]
    fn test_safe_media_id_blocks_path_traversal() {
        assert!(is_safe_media_id("550e8400-e29b-41d4-a716-446655440000"));
        assert!(!is_safe_media_id("../secret"));
        assert!(!is_safe_media_id("..\\secret"));
        assert!(!is_safe_media_id("foo/bar"));
        assert!(!is_safe_media_id(""));
    }

    #[test]
    fn test_forbidden_ip_blocks_ssrf_targets() {
        assert!(is_forbidden_ip("127.0.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("0.0.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("10.0.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("100.64.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("192.168.1.1".parse().unwrap()));
        assert!(is_forbidden_ip("169.254.169.254".parse().unwrap()));
        assert!(is_forbidden_ip("198.18.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("240.0.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("::1".parse().unwrap()));
        assert!(is_forbidden_ip("fe80::1".parse().unwrap()));
        assert!(is_forbidden_ip("fec0::1".parse().unwrap()));
        assert!(is_forbidden_ip("64:ff9b::127.0.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_forbidden_ip("8.8.8.8".parse().unwrap()));
        assert!(!is_forbidden_ip("1.1.1.1".parse().unwrap()));
    }
}
