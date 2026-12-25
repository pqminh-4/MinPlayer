//! Synced `.lrc` Karaoke Lyrics Parser for MinPlayer.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LrcLine {
    pub timestamp_ms: i64,
    pub text: String,
}

/// Parses standard `[mm:ss.xx]` / `[mm:ss.xxx]` synced LRC content into chronologically sorted lines.
pub fn parse_lrc_lines(raw: &str) -> Vec<LrcLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut rest = trimmed;
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..end];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
            }
            rest = &rest[end + 1..];
        }
        let lyric = rest.trim();
        if !timestamps.is_empty() && !lyric.is_empty() {
            for ts in timestamps {
                lines.push(LrcLine {
                    timestamp_ms: ts,
                    text: lyric.to_string(),
                });
            }
        }
    }
    lines.sort_by_key(|l| l.timestamp_ms);
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<i64> {
    let (min_str, sec_part) = tag.split_once(':')?;
    let mins: i64 = min_str.trim().parse().ok()?;
    let (sec_str, frac_str) = match sec_part.split_once('.').or_else(|| sec_part.split_once(':')) {
        Some((s, f)) => (s, f),
        None => (sec_part, "0"),
    };
    let secs: i64 = sec_str.trim().parse().ok()?;
    let frac_clean = frac_str.trim();
    if !frac_clean.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let frac_ms: i64 = match frac_clean.len() {
        0 => 0,
        1 => frac_clean.parse::<i64>().ok()? * 100,
        2 => frac_clean.parse::<i64>().ok()? * 10,
        _ => frac_clean.get(..3)?.parse::<i64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

/// Returns the index of the currently active karaoke line for `position_ms`.
pub fn active_lrc_index(lines: &[LrcLine], position_ms: i64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let idx = lines.partition_point(|l| l.timestamp_ms <= position_ms);
    if idx == 0 {
        Some(0)
    } else {
        Some(idx - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_and_tracks_active_line() {
        let sample = "[00:05.50] Ánh cực quang trên kính mờ\n[00:12.250] MinPlayer Borealis Emerald\n";
        let lines = parse_lrc_lines(sample);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].timestamp_ms, 5500);
        assert_eq!(lines[1].timestamp_ms, 12250);
        assert_eq!(active_lrc_index(&lines, 6000), Some(0));
        assert_eq!(active_lrc_index(&lines, 13000), Some(1));
    }

    #[test]
    fn malformed_utf8_fractional_timestamp_never_panics() {
        let malformed = "[00:01.ế] Dòng lỗi UTF-8\n[00:02.á1] Dòng lỗi 2\n[00:03.50] Dòng hợp lệ\n";
        let lines = parse_lrc_lines(malformed);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].timestamp_ms, 3500);
        assert_eq!(lines[0].text, "Dòng hợp lệ");
    }
}
