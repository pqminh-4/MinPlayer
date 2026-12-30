use crate::media::decode_text_bytes;
use crate::models::{LyricsLookupResponse, ParsedM3uEntry};
use base64::Engine;
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use regex::Regex;
use serde::Deserialize;
use std::path::Path;
use std::sync::OnceLock;

const DPAPI_PREFIX: &str = "dpapi:";

/// Encrypt a sensitive setting (e.g. TMDB API Key) using Windows DPAPI (`CryptProtectData`),
/// scoped to the current Windows user profile.
#[cfg(target_os = "windows")]
pub fn protect_secret(plain: &str) -> String {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let trimmed = plain.trim();
    if trimmed.is_empty() || trimmed.starts_with(DPAPI_PREFIX) {
        return trimmed.to_string();
    }
    let bytes = trimmed.as_bytes();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    unsafe {
        let ok = CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        );
        if ok != 0 && !out_blob.pbData.is_null() && out_blob.cbData > 0 {
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let encoded = base64::engine::general_purpose::STANDARD.encode(slice);
            LocalFree(out_blob.pbData as _);
            return format!("{DPAPI_PREFIX}{encoded}");
        }
    }
    trimmed.to_string()
}

#[cfg(not(target_os = "windows"))]
pub fn protect_secret(plain: &str) -> String {
    plain.trim().to_string()
}

/// Decrypt a DPAPI-protected setting back to plaintext (transparently passes through legacy plaintext values).
#[cfg(target_os = "windows")]
pub fn unprotect_secret(stored: &str) -> String {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) else {
        return stored.to_string();
    };
    let Ok(mut raw) = base64::engine::general_purpose::STANDARD.decode(b64) else {
        return String::new();
    };
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: raw.len() as u32,
        pbData: raw.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    unsafe {
        let ok = CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        );
        if ok != 0 && !out_blob.pbData.is_null() {
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let plain = String::from_utf8_lossy(slice).into_owned();
            LocalFree(out_blob.pbData as _);
            return plain;
        }
    }
    String::new()
}

#[cfg(not(target_os = "windows"))]
pub fn unprotect_secret(stored: &str) -> String {
    stored.strip_prefix(DPAPI_PREFIX).unwrap_or(stored).to_string()
}

fn shared_online_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(concat!("MinPlayer/", env!("CARGO_PKG_VERSION"), " (MinStudio)"))
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn lrc_ts_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\d{1,3}:\d{2}(?:[.:]\d{1,3})?\]").unwrap())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibRecord {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

pub async fn lookup_lyrics(
    file_path: Option<&str>,
    lyrics_path: Option<&str>,
    title: &str,
    artist: Option<&str>,
    album: Option<&str>,
    duration_ms: i64,
    allow_online: bool,
) -> LyricsLookupResponse {
    // 1. Priority: Sidecar .lrc file (supports UTF-8 / UTF-16 BOM / lossy ANSI)
    if let Some(lp) = lyrics_path {
        if let Ok(bytes) = tokio::fs::read(lp).await {
            let content = decode_text_bytes(&bytes);
            if !content.trim().is_empty() {
                let is_synced = lrc_ts_regex().is_match(&content);
                return LyricsLookupResponse {
                    source: "local".into(),
                    synced_lyrics: if is_synced { Some(content.clone()) } else { None },
                    plain_lyrics: if is_synced { None } else { Some(content) },
                };
            }
        }
    }

    // 2. Priority: Embedded tag lyrics inside audio file (offloaded from async worker)
    if let Some(fp) = file_path {
        let fp_owned = fp.to_string();
        let embedded = tokio::task::spawn_blocking(move || {
            let tagged = Probe::open(Path::new(&fp_owned)).and_then(|p| p.read()).ok()?;
            let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
            let text = tag.get_string(&ItemKey::Lyrics)?;
            if text.trim().is_empty() {
                None
            } else {
                Some(text.to_string())
            }
        })
        .await
        .ok()
        .flatten();

        if let Some(text) = embedded {
            let is_synced = lrc_ts_regex().is_match(&text);
            let (synced_lyrics, plain_lyrics) = if is_synced {
                (Some(text), None)
            } else {
                (None, Some(text))
            };
            return LyricsLookupResponse {
                source: "embedded".into(),
                synced_lyrics,
                plain_lyrics,
            };
        }
    }

    // 3. Priority: Free LRCLIB online API (only when permitted by user privacy setting)
    if !allow_online {
        return LyricsLookupResponse {
            source: "none".into(),
            synced_lyrics: None,
            plain_lyrics: None,
        };
    }

    let client = match shared_online_client() {
        Ok(c) => c,
        Err(_) => {
            return LyricsLookupResponse {
                source: "none".into(),
                synced_lyrics: None,
                plain_lyrics: None,
            }
        }
    };

    let clean_title = title.trim();
    let clean_artist = artist.unwrap_or("").trim();

    if !clean_artist.is_empty() {
        let mut url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}",
            urlencoding::encode(clean_title),
            urlencoding::encode(clean_artist)
        );
        if let Some(al) = album {
            if !al.trim().is_empty() {
                url.push_str(&format!("&album_name={}", urlencoding::encode(al.trim())));
            }
        }
        if duration_ms > 0 {
            url.push_str(&format!("&duration={}", duration_ms / 1000));
        }

        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(rec) = resp.json::<LrcLibRecord>().await {
                    if rec.synced_lyrics.is_some() || rec.plain_lyrics.is_some() {
                        return LyricsLookupResponse {
                            source: "lrclib".into(),
                            synced_lyrics: rec.synced_lyrics,
                            plain_lyrics: rec.plain_lyrics,
                        };
                    }
                }
            }
        }
    }

    // Fallback search endpoint
    let query = if clean_artist.is_empty() {
        clean_title.to_string()
    } else {
        format!("{clean_title} {clean_artist}")
    };
    let search_url = format!(
        "https://lrclib.net/api/search?q={}",
        urlencoding::encode(&query)
    );
    if let Ok(resp) = client.get(&search_url).send().await {
        if resp.status().is_success() {
            if let Ok(list) = resp.json::<Vec<LrcLibRecord>>().await {
                if let Some(best) = list
                    .iter()
                    .find(|r| r.synced_lyrics.as_deref().map(|s| !s.is_empty()).unwrap_or(false))
                    .or_else(|| list.first())
                {
                    return LyricsLookupResponse {
                        source: "lrclib".into(),
                        synced_lyrics: best.synced_lyrics.clone(),
                        plain_lyrics: best.plain_lyrics.clone(),
                    };
                }
            }
        }
    }

    LyricsLookupResponse {
        source: "none".into(),
        synced_lyrics: None,
        plain_lyrics: None,
    }
}

#[derive(Deserialize)]
struct TmdbSearchResponse {
    results: Vec<TmdbResult>,
}

#[derive(Deserialize)]
struct TmdbResult {
    media_type: Option<String>,
    poster_path: Option<String>,
}

pub async fn fetch_tmdb_poster(
    title: &str,
    year: Option<i32>,
    api_key: &str,
    cache_dir: &Path,
    media_id: &str,
    language: Option<&str>,
) -> Result<String, String> {
    let key_trimmed = api_key.trim();
    if key_trimmed.is_empty() {
        return Err("TMDB API key is empty".into());
    }
    let client = shared_online_client()?;
    let lang = match language.unwrap_or("vi") {
        "en" | "en-US" => "en-US",
        _ => "vi-VN",
    };

    // Support both TMDB v4 Bearer Read Access Token and v3 API Key; never leak secrets in error strings
    let is_bearer = key_trimmed.len() > 40 && key_trimmed.contains('.');
    let mut url = format!(
        "https://api.themoviedb.org/3/search/multi?query={}&language={}",
        urlencoding::encode(title.trim()),
        lang
    );
    if !is_bearer {
        url.push_str(&format!("&api_key={}", urlencoding::encode(key_trimmed)));
    }
    if let Some(y) = year {
        url.push_str(&format!("&year={y}"));
    }

    let mut req = client.get(&url);
    if is_bearer {
        req = req.bearer_auth(key_trimmed);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("TMDB request failed: {}", e.without_url()))?;
    if !resp.status().is_success() {
        return Err(format!("TMDB HTTP {}", resp.status()));
    }
    let data: TmdbSearchResponse = resp.json().await.map_err(|e| e.without_url().to_string())?;
    let poster_rel = data
        .results
        .into_iter()
        .filter(|r| r.media_type.as_deref() != Some("person"))
        .find_map(|r| r.poster_path)
        .ok_or_else(|| "No TMDB poster found".to_string())?;

    let img_url = format!("https://image.tmdb.org/t/p/w500{poster_rel}");
    let img_resp = client
        .get(&img_url)
        .send()
        .await
        .map_err(|e| format!("TMDB image download failed: {}", e.without_url()))?;
    if !img_resp.status().is_success() {
        return Err(format!("TMDB image HTTP {}", img_resp.status()));
    }
    let bytes = img_resp
        .bytes()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if bytes.is_empty() {
        return Err("TMDB returned empty poster image".into());
    }

    let art_dir = cache_dir.join("artwork");
    tokio::fs::create_dir_all(&art_dir)
        .await
        .map_err(|e| e.to_string())?;

    // Remove previous TMDB posters for this media item to prevent cache file leaks
    let old_prefix = format!("{media_id}_tmdb_");
    if let Ok(mut rd) = tokio::fs::read_dir(&art_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&old_prefix) && name.ends_with(".jpg") {
                    let _ = tokio::fs::remove_file(entry.path()).await;
                }
            }
        }
    }

    let ts = chrono::Utc::now().timestamp_millis();
    let out_path = art_dir.join(format!("{media_id}_tmdb_{ts}.jpg"));
    tokio::fs::write(&out_path, &bytes)
        .await
        .map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().to_string())
}

pub fn parse_m3u_content(content: &str) -> Vec<ParsedM3uEntry> {
    static RE_GROUP: OnceLock<Regex> = OnceLock::new();
    static RE_LOGO: OnceLock<Regex> = OnceLock::new();
    let re_group = RE_GROUP.get_or_init(|| Regex::new(r#"group-title="([^"]*)""#).unwrap());
    let re_logo = RE_LOGO.get_or_init(|| Regex::new(r#"tvg-logo="([^"]*)""#).unwrap());

    let mut entries = Vec::new();
    let mut pending_title: Option<String> = None;
    let mut pending_group: Option<String> = None;
    let mut pending_logo: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTINF") {
            pending_group = re_group
                .captures(line)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().trim().to_string())
                .filter(|s| !s.is_empty());
            pending_logo = re_logo
                .captures(line)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().trim().to_string())
                .filter(|s| !s.is_empty());
            pending_title = line
                .rsplit_once(',')
                .map(|(_, t)| t.trim().to_string())
                .filter(|s| !s.is_empty());
        } else if !line.starts_with('#') && (line.starts_with("http://") || line.starts_with("https://")) {
            let title = pending_title
                .take()
                .unwrap_or_else(|| line.split('/').next_back().unwrap_or("Live Stream").to_string());
            entries.push(ParsedM3uEntry {
                title,
                url: line.to_string(),
                group: pending_group.take(),
                logo: pending_logo.take(),
            });
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_m3u_playlist() {
        let m3u = r#"
#EXTM3U
#EXTINF:-1 tvg-logo="https://img.example/lofi.png" group-title="Lo-Fi Radio",Aurora Chill Beats
https://streams.example.com/lofi/playlist.m3u8
#EXTINF:-1 group-title="Cinema",Demo 4K Stream
https://streams.example.com/movie.mp4
"#;
        let parsed = parse_m3u_content(m3u);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "Aurora Chill Beats");
        assert_eq!(parsed[0].group.as_deref(), Some("Lo-Fi Radio"));
        assert_eq!(parsed[0].logo.as_deref(), Some("https://img.example/lofi.png"));
        assert_eq!(parsed[1].url, "https://streams.example.com/movie.mp4");
    }
}
