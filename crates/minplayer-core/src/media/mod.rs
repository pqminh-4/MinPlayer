pub mod ffmpeg;
pub mod scanner;

use std::path::Path;

/// Decode text bytes supporting UTF-8, UTF-8 BOM, UTF-16 LE/BE BOM, and lossy ANSI/UTF-8 fallback.
pub fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
        let (chunks, _) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = chunks
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 2 {
        let (chunks, _) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = chunks
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(valid) => valid.to_string(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Safely read a user-selected text file restricted to an extension allowlist and byte limit.
pub fn read_allowed_text_file(
    path: &Path,
    allowed_exts: &[&str],
    max_bytes: u64,
) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if !allowed_exts.iter().any(|allowed| *allowed == ext) {
        return Err(format!(
            "Định dạng tệp '.{ext}' không được phép đọc (chỉ hỗ trợ: {})",
            allowed_exts.join(", ")
        ));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("Không thể đọc tệp: {e}"))?;
    if !meta.is_file() {
        return Err("Đường dẫn không phải là tệp hợp lệ".into());
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "Tệp quá lớn ({} MB, tối đa {} MB)",
            meta.len() / (1024 * 1024),
            max_bytes / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Không thể đọc tệp: {e}"))?;
    Ok(decode_text_bytes(&bytes))
}

/// Remove cached artwork (only if located inside cache_dir), storyboard sprites, and extracted VTTs for a media item.
pub fn cleanup_cached_media_files(cache_dir: &Path, media_id: &str, artwork_path: Option<&str>) {
    let art_cache = cache_dir.join("artwork");
    if let Some(art) = artwork_path {
        let art_path = Path::new(art);
        if art_path.starts_with(&art_cache) && art_path.is_file() {
            let _ = std::fs::remove_file(art_path);
        }
    }
    for ext in ["jpg", "png", "webp"] {
        let candidate = art_cache.join(format!("{media_id}.{ext}"));
        if candidate.is_file() {
            let _ = std::fs::remove_file(candidate);
        }
    }
    let art_prefix = format!("{media_id}_");
    if let Ok(entries) = std::fs::read_dir(&art_cache) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(&art_prefix)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    let sb_dir = cache_dir.join("storyboards");
    let sb_prefix = format!("{media_id}_");
    let sb_legacy = sb_dir.join(format!("{media_id}.jpg"));
    if sb_legacy.is_file() {
        let _ = std::fs::remove_file(sb_legacy);
    }
    if let Ok(entries) = std::fs::read_dir(&sb_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(&sb_prefix)
                && name.ends_with(".jpg")
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    let sub_dir = cache_dir.join("subtitles");
    let prefix = format!("{media_id}_");
    if let Ok(entries) = std::fs::read_dir(&sub_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(&prefix) && name.ends_with(".vtt") {
                    let _ = std::fs::remove_file(entry.path());
                }
        }
    }
}
