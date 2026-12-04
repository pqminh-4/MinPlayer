use crate::models::{LyricsLookupResponse, ParsedM3uEntry};
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use regex::Regex;
use serde::Deserialize;
use std::path::Path;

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
    // 1. Priority: Sidecar .lrc file
    if let Some(lp) = lyrics_path {
        if let Ok(content) = std::fs::read_to_string(lp) {
            if !content.trim().is_empty() {
                return LyricsLookupResponse {
                    source: "local".into(),
                    synced_lyrics: Some(content),
                    plain_lyrics: None,
                };
            }
        }
    }

    // 2. Priority: Embedded tag lyrics inside audio file
    if let Some(fp) = file_path {
        if let Ok(tagged) = Probe::open(Path::new(fp)).and_then(|p| p.read()) {
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(text) = tag.get_string(&ItemKey::Lyrics) {
                    if !text.trim().is_empty() {
                        let is_synced = text.contains("[0") || text.contains("[1");
                        return LyricsLookupResponse {
                            source: "embedded".into(),
                            synced_lyrics: if is_synced { Some(text.to_string()) } else { None },
                            plain_lyrics: if is_synced { None } else { Some(text.to_string()) },
                        };
                    }
                }
            }
        }
    }

    // 3. Priority: Free LRCLIB online API
    let client = match reqwest::Client::builder()
        .user_agent("MinPlayer/1.0 (Aurora Glass Media Suite)")
        .timeout(std::time::Duration::from_secs(8))
        .build()
    {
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
    poster_path: Option<String>,
}

pub async fn fetch_tmdb_poster(
    title: &str,
    year: Option<i32>,
    api_key: &str,
    cache_dir: &Path,
    media_id: &str,
) -> Result<String, String> {
    if api_key.trim().is_empty() {
        return Err("TMDB API key is empty".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let mut url = format!(
        "https://api.themoviedb.org/3/search/multi?api_key={}&query={}&language=vi-VN",
        urlencoding::encode(api_key.trim()),
        urlencoding::encode(title.trim())
    );
    if let Some(y) = year {
        url.push_str(&format!("&year={y}"));
    }

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("TMDB request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("TMDB HTTP {}", resp.status()));
    }
    let data: TmdbSearchResponse = resp.json().await.map_err(|e| e.to_string())?;
    let poster_rel = data
        .results
        .into_iter()
        .find_map(|r| r.poster_path)
        .ok_or_else(|| "No TMDB poster found".to_string())?;

    let img_url = format!("https://image.tmdb.org/t/p/w500{poster_rel}");
    let bytes = client
        .get(&img_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;

    let art_dir = cache_dir.join("artwork");
    std::fs::create_dir_all(&art_dir).map_err(|e| e.to_string())?;
    let out_path = art_dir.join(format!("{media_id}_tmdb.jpg"));
    std::fs::write(&out_path, &bytes).map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().to_string())
}

pub fn parse_m3u_content(content: &str) -> Vec<ParsedM3uEntry> {
    let mut entries = Vec::new();
    let re_group = Regex::new(r#"group-title="([^"]*)""#).unwrap();
    let re_logo = Regex::new(r#"tvg-logo="([^"]*)""#).unwrap();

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
                .unwrap_or_else(|| line.split('/').last().unwrap_or("Live Stream").to_string());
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
