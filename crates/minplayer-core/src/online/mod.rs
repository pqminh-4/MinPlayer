use crate::media::decode_text_bytes;
use crate::models::{LyricsLookupResponse, ParsedM3uEntry, TmdbMetadataResult};
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use regex::Regex;
use serde::Deserialize;
use std::path::Path;
use std::sync::OnceLock;

fn shared_online_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(format!(
                    "MinPlayer/{} (Aether Studio Pro)",
                    env!("CARGO_PKG_VERSION")
                ))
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
) -> LyricsLookupResponse {
    // 1. Priority: Sidecar .lrc file (supports UTF-8 / UTF-16 BOM / lossy ANSI)
    if let Some(lp) = lyrics_path
        && let Ok(bytes) = tokio::fs::read(lp).await {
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

    // 3. Priority: Free LRCLIB online API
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
        if let Some(al) = album
            && !al.trim().is_empty() {
                url.push_str(&format!("&album_name={}", urlencoding::encode(al.trim())));
            }
        if duration_ms > 0 {
            url.push_str(&format!("&duration={}", duration_ms / 1000));
        }

        if let Ok(resp) = client.get(&url).send().await
            && resp.status().is_success()
                && let Ok(rec) = resp.json::<LrcLibRecord>().await
                    && (rec.synced_lyrics.is_some() || rec.plain_lyrics.is_some()) {
                        return LyricsLookupResponse {
                            source: "lrclib".into(),
                            synced_lyrics: rec.synced_lyrics,
                            plain_lyrics: rec.plain_lyrics,
                        };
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
    if let Ok(resp) = client.get(&search_url).send().await
        && resp.status().is_success()
            && let Ok(list) = resp.json::<Vec<LrcLibRecord>>().await
                && let Some(best) = list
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
    backdrop_path: Option<String>,
    overview: Option<String>,
    vote_average: Option<f32>,
    release_date: Option<String>,
    first_air_date: Option<String>,
}

/// Fetches Poster (w500), Backdrop (w1280), Overview (with EN fallback if VI is empty),
/// Rating ★, and Release Year from TMDB `/search/multi`.
pub async fn fetch_tmdb_metadata(
    title: &str,
    year: Option<i32>,
    api_key: &str,
    cache_dir: &Path,
    media_id: &str,
    language: Option<&str>,
) -> Result<TmdbMetadataResult, String> {
    if api_key.trim().is_empty() {
        return Err("TMDB API key is empty".into());
    }
    let client = shared_online_client()?;
    let lang = match language.unwrap_or("vi") {
        "en" | "en-US" => "en-US",
        _ => "vi-VN",
    };

    let fetch_for_lang = |lang_code: &'static str| {
        let mut url = format!(
            "https://api.themoviedb.org/3/search/multi?api_key={}&query={}&language={}",
            urlencoding::encode(api_key.trim()),
            urlencoding::encode(title.trim()),
            lang_code
        );
        if let Some(y) = year {
            url.push_str(&format!("&year={y}"));
        }
        url
    };

    let resp = client
        .get(fetch_for_lang(lang))
        .send()
        .await
        .map_err(|e| format!("TMDB request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("TMDB HTTP {}", resp.status()));
    }
    let data: TmdbSearchResponse = resp.json().await.map_err(|e| e.to_string())?;
    let mut best = data
        .results
        .into_iter()
        .filter(|r| r.media_type.as_deref() != Some("person"))
        .find(|r| r.poster_path.is_some() || r.backdrop_path.is_some())
        .ok_or_else(|| "No TMDB match found".to_string())?;

    // If Vietnamese overview is missing, gracefully fetch English overview as fallback
    if lang == "vi-VN"
        && best
            .overview
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
        && let Ok(en_resp) = client.get(fetch_for_lang("en-US")).send().await
        && en_resp.status().is_success()
        && let Ok(en_data) = en_resp.json::<TmdbSearchResponse>().await
        && let Some(en_best) = en_data
            .results
            .into_iter()
            .find(|r| r.media_type.as_deref() != Some("person"))
    {
        if en_best
            .overview
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            best.overview = en_best.overview;
        }
        if best.backdrop_path.is_none() {
            best.backdrop_path = en_best.backdrop_path;
        }
    }

    let art_dir = cache_dir.join("artwork");
    tokio::fs::create_dir_all(&art_dir)
        .await
        .map_err(|e| e.to_string())?;
    let ts = chrono::Utc::now().timestamp_millis();

    let mut local_poster: Option<String> = None;
    if let Some(ref poster_rel) = best.poster_path {
        let img_url = format!("https://image.tmdb.org/t/p/w500{poster_rel}");
        if let Ok(img_resp) = client.get(&img_url).send().await
            && img_resp.status().is_success()
            && let Ok(bytes) = img_resp.bytes().await
            && !bytes.is_empty()
        {
            let out_path = art_dir.join(format!("{media_id}_tmdb_{ts}.jpg"));
            if tokio::fs::write(&out_path, &bytes).await.is_ok() {
                local_poster = Some(out_path.to_string_lossy().to_string());
            }
        }
    }

    let mut local_backdrop: Option<String> = None;
    if let Some(ref bd_rel) = best.backdrop_path {
        let bd_url = format!("https://image.tmdb.org/t/p/w1280{bd_rel}");
        if let Ok(bd_resp) = client.get(&bd_url).send().await
            && bd_resp.status().is_success()
            && let Ok(bytes) = bd_resp.bytes().await
            && !bytes.is_empty()
        {
            let out_path = art_dir.join(format!("{media_id}_backdrop_{ts}.jpg"));
            if tokio::fs::write(&out_path, &bytes).await.is_ok() {
                local_backdrop = Some(out_path.to_string_lossy().to_string());
            }
        }
    }

    let parsed_year = best
        .release_date
        .as_deref()
        .or(best.first_air_date.as_deref())
        .and_then(|d| d.get(0..4))
        .and_then(|y| y.parse::<i32>().ok());
    let rating = best.vote_average.filter(|&v| v > 0.0);
    let overview = best
        .overview
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if local_poster.is_none() && local_backdrop.is_none() && overview.is_none() {
        return Err("TMDB returned no usable poster or metadata".into());
    }

    Ok(TmdbMetadataResult {
        poster_path: local_poster,
        backdrop_path: local_backdrop,
        overview,
        rating,
        year: parsed_year,
    })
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
