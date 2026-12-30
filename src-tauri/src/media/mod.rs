pub mod ffmpeg;
pub mod job_object;
pub mod path_utils;
pub mod scanner;
pub mod watcher;

use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub artwork_bytes: u64,
    pub storyboard_bytes: u64,
    pub subtitle_bytes: u64,
    pub total_bytes: u64,
    pub file_count: usize,
}

/// Pure-Rust FIPS 180-4 SHA-256 hex digest (used for deduplicating embedded album artwork).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

/// Windows-1258 (Vietnamese ANSI) decoding table for byte range 0x80..=0xFF.
const CP1258_HIGH: [char; 128] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{008A}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{008E}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{009A}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{009E}', '\u{0178}',
    '\u{00A0}', '\u{00A1}', '\u{00A2}', '\u{00A3}', '\u{00A4}', '\u{00A5}', '\u{00A6}', '\u{00A7}',
    '\u{00A8}', '\u{00A9}', '\u{00AA}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{00AF}',
    '\u{00B0}', '\u{00B1}', '\u{00B2}', '\u{00B3}', '\u{00B4}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{00B8}', '\u{00B9}', '\u{00BA}', '\u{00BB}', '\u{00BC}', '\u{00BD}', '\u{00BE}', '\u{00BF}',
    '\u{00C0}', '\u{00C1}', '\u{00C2}', '\u{0102}', '\u{00C4}', '\u{00C5}', '\u{00C6}', '\u{00C7}',
    '\u{00C8}', '\u{00C9}', '\u{00CA}', '\u{00CB}', '\u{0300}', '\u{00CD}', '\u{00CE}', '\u{00CF}',
    '\u{0110}', '\u{00D1}', '\u{0309}', '\u{00D3}', '\u{00D4}', '\u{01A0}', '\u{00D6}', '\u{00D7}',
    '\u{00D8}', '\u{00D9}', '\u{00DA}', '\u{00DB}', '\u{00DC}', '\u{01AF}', '\u{0303}', '\u{00DF}',
    '\u{00E0}', '\u{00E1}', '\u{00E2}', '\u{0103}', '\u{00E4}', '\u{00E5}', '\u{00E6}', '\u{00E7}',
    '\u{00E8}', '\u{00E9}', '\u{00EA}', '\u{00EB}', '\u{0301}', '\u{00ED}', '\u{00EE}', '\u{00EF}',
    '\u{0111}', '\u{00F1}', '\u{0323}', '\u{00F3}', '\u{00F4}', '\u{01A1}', '\u{00F6}', '\u{00F7}',
    '\u{00F8}', '\u{00F9}', '\u{00FA}', '\u{00FB}', '\u{00FC}', '\u{01B0}', '\u{20AB}', '\u{00FF}',
];

/// Windows-1252 (Western ANSI) decoding table for byte range 0x80..=0xFF.
const CP1252_HIGH: [char; 128] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    '\u{00A0}', '\u{00A1}', '\u{00A2}', '\u{00A3}', '\u{00A4}', '\u{00A5}', '\u{00A6}', '\u{00A7}',
    '\u{00A8}', '\u{00A9}', '\u{00AA}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{00AF}',
    '\u{00B0}', '\u{00B1}', '\u{00B2}', '\u{00B3}', '\u{00B4}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{00B8}', '\u{00B9}', '\u{00BA}', '\u{00BB}', '\u{00BC}', '\u{00BD}', '\u{00BE}', '\u{00BF}',
    '\u{00C0}', '\u{00C1}', '\u{00C2}', '\u{00C3}', '\u{00C4}', '\u{00C5}', '\u{00C6}', '\u{00C7}',
    '\u{00C8}', '\u{00C9}', '\u{00CA}', '\u{00CB}', '\u{00CC}', '\u{00CD}', '\u{00CE}', '\u{00CF}',
    '\u{00D0}', '\u{00D1}', '\u{00D2}', '\u{00D3}', '\u{00D4}', '\u{00D5}', '\u{00D6}', '\u{00D7}',
    '\u{00D8}', '\u{00D9}', '\u{00DA}', '\u{00DB}', '\u{00DC}', '\u{00DD}', '\u{00DE}', '\u{00DF}',
    '\u{00E0}', '\u{00E1}', '\u{00E2}', '\u{00E3}', '\u{00E4}', '\u{00E5}', '\u{00E6}', '\u{00E7}',
    '\u{00E8}', '\u{00E9}', '\u{00EA}', '\u{00EB}', '\u{00EC}', '\u{00ED}', '\u{00EE}', '\u{00EF}',
    '\u{00F0}', '\u{00F1}', '\u{00F2}', '\u{00F3}', '\u{00F4}', '\u{00F5}', '\u{00F6}', '\u{00F7}',
    '\u{00F8}', '\u{00F9}', '\u{00FA}', '\u{00FB}', '\u{00FC}', '\u{00FD}', '\u{00FE}', '\u{00FF}',
];

fn looks_like_windows_1258(bytes: &[u8]) -> bool {
    // Detect Vietnamese Windows-1258 combining tone marks (0xCC, 0xD2, 0xDE, 0xEC, 0xF2)
    // immediately following a vowel byte, or Vietnamese-specific letters (đ=0xF0, ă=0xE3, ơ=0xF5, ư=0xFD).
    let mut vn_signals = 0usize;
    for w in bytes.windows(2) {
        let prev = w[0];
        let cur = w[1];
        let is_vowel = matches!(
            prev,
            b'a' | b'e' | b'i' | b'o' | b'u' | b'y'
                | b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'
                | 0xC2 | 0xC3 | 0xCA | 0xD4 | 0xD5 | 0xDD
                | 0xE2 | 0xE3 | 0xEA | 0xF4 | 0xF5 | 0xFD
        );
        if is_vowel && matches!(cur, 0xCC | 0xD2 | 0xDE | 0xEC | 0xF2) {
            vn_signals += 2;
        }
    }
    if bytes.iter().any(|&b| matches!(b, 0xD0 | 0xF0 | 0xD5 | 0xF5 | 0xDD | 0xFD)) {
        vn_signals += 1;
    }
    vn_signals >= 2
}

fn decode_single_byte(bytes: &[u8], table: &[char; 128]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(table[(b - 0x80) as usize]);
        }
    }
    out
}

/// Decode text bytes supporting UTF-8, UTF-8 BOM, UTF-16 LE/BE BOM, and Windows-1258 / Windows-1252 ANSI fallback.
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
        Err(_) => {
            if looks_like_windows_1258(bytes) {
                decode_single_byte(bytes, &CP1258_HIGH)
            } else {
                decode_single_byte(bytes, &CP1252_HIGH)
            }
        }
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
            "Unsupported file extension '.{ext}' (allowed: {})",
            allowed_exts.join(", ")
        ));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("Failed to read file metadata: {e}"))?;
    if !meta.is_file() {
        return Err("Path is not a valid file".into());
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "File is too large ({} MB, max {} MB)",
            meta.len() / (1024 * 1024),
            max_bytes / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read file: {e}"))?;
    Ok(decode_text_bytes(&bytes))
}

/// Remove cached artwork (only if per-item and located inside cache_dir), storyboard sprite, and extracted VTTs.
/// Shared content-addressed artwork (`hash_*.jpg`) is preserved until cleared as orphaned by `clear_media_cache`.
pub fn cleanup_cached_media_files(cache_dir: &Path, media_id: &str, artwork_path: Option<&str>) {
    if let Some(art) = artwork_path {
        let art_path = Path::new(art);
        let art_cache = cache_dir.join("artwork");
        let is_shared_hash = art_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("hash_"))
            .unwrap_or(false);
        if !is_shared_hash && art_path.starts_with(&art_cache) && art_path.is_file() {
            let _ = std::fs::remove_file(art_path);
        }
    }

    let sb_path = ffmpeg::FfmpegToolkit::storyboard_file_path(cache_dir, media_id);
    if sb_path.is_file() {
        let _ = std::fs::remove_file(sb_path);
    }

    let sub_dir = cache_dir.join("subtitles");
    let prefix = format!("{media_id}_");
    if let Ok(entries) = std::fs::read_dir(&sub_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&prefix) && name.ends_with(".vtt") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

fn dir_size_and_count(dir: &Path) -> (u64, usize) {
    let mut total = 0u64;
    let mut count = 0usize;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Ok(m) = entry.metadata() {
                    total += m.len();
                    count += 1;
                }
            } else if p.is_dir() {
                let (sub_bytes, sub_count) = dir_size_and_count(&p);
                total += sub_bytes;
                count += sub_count;
            }
        }
    }
    (total, count)
}

pub fn compute_cache_stats(cache_dir: &Path) -> CacheStats {
    let (artwork_bytes, c1) = dir_size_and_count(&cache_dir.join("artwork"));
    let (storyboard_bytes, c2) = dir_size_and_count(&cache_dir.join("storyboards"));
    let (subtitle_bytes, c3) = dir_size_and_count(&cache_dir.join("subtitles"));
    CacheStats {
        artwork_bytes,
        storyboard_bytes,
        subtitle_bytes,
        total_bytes: artwork_bytes + storyboard_bytes + subtitle_bytes,
        file_count: c1 + c2 + c3,
    }
}

/// Clears regenerated caches (storyboards & extracted subtitles) and removes orphaned artwork files
/// not referenced by any current `media_items` row. Returns total freed bytes.
pub fn clear_media_cache(cache_dir: &Path, referenced_artwork_keys: &HashSet<String>) -> u64 {
    let mut freed = 0u64;

    for sub in ["storyboards", "subtitles"] {
        let dir = cache_dir.join(sub);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&p).is_ok() {
                        freed += len;
                    }
                } else if p.is_dir() {
                    let (sub_len, _) = dir_size_and_count(&p);
                    if std::fs::remove_dir_all(&p).is_ok() {
                        freed += sub_len;
                    }
                }
            }
        }
    }

    let art_dir = cache_dir.join("artwork");
    if let Ok(entries) = std::fs::read_dir(&art_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let key = path_utils::canonical_path_key(&p.to_string_lossy());
                if !referenced_artwork_keys.contains(&key) {
                    let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&p).is_ok() {
                        freed += len;
                    }
                }
            }
        }
    }

    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_nist_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn test_decode_windows_1258_vietnamese() {
        // "Đường" in Windows-1258: Đ (0xD0) + ư (0xFD) + ơ (0xF5) + grave (0xCC) + n + g
        let bytes = [0xD0u8, 0xFD, 0xF5, 0xCC, b'n', b'g'];
        let decoded = decode_text_bytes(&bytes);
        assert!(decoded.starts_with('Đ'));
        assert!(decoded.contains('ư'));
        assert!(decoded.contains('ơ'));
        assert!(decoded.contains('\u{0300}'));
        assert!(!decoded.contains('\u{FFFD}'));
    }

    #[test]
    fn test_decode_windows_1252_fallback() {
        // "Café — résumé" in Windows-1252 (0xE9 = é, 0x97 = —)
        let bytes = [b'C', b'a', b'f', 0xE9, b' ', 0x97, b' ', b'r', 0xE9, b's', b'u', b'm', 0xE9];
        let decoded = decode_text_bytes(&bytes);
        assert_eq!(decoded, "Café — résumé");
    }
}
