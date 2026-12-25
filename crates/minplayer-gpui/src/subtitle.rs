//! SRT / WebVTT / ASS subtitle parser & live timestamp lookup for Cinema Pro.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

fn parse_hms_ms(raw: &str) -> Option<i64> {
    let cleaned = raw.trim().replace(',', ".");
    let parts: Vec<&str> = cleaned.split(':').collect();
    let (h, m, s_part) = match parts.len() {
        3 => (
            parts[0].trim().parse::<i64>().ok()?,
            parts[1].trim().parse::<i64>().ok()?,
            parts[2].trim(),
        ),
        2 => (0, parts[0].trim().parse::<i64>().ok()?, parts[1].trim()),
        _ => return None,
    };
    let (sec, ms) = match s_part.split_once('.') {
        Some((s, frac)) => {
            let s_val = s.parse::<i64>().ok()?;
            let mut f = frac.chars().take(3).collect::<String>();
            while f.len() < 3 {
                f.push('0');
            }
            let ms_val = f.parse::<i64>().ok()?;
            (s_val, ms_val)
        }
        None => (s_part.parse::<i64>().ok()?, 0),
    };
    Some(((h * 3600 + m * 60 + sec) * 1000) + ms)
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_angle = false;
    let mut in_brace = false;
    for ch in s.chars() {
        match ch {
            '<' => in_angle = true,
            '>' => in_angle = false,
            '{' => in_brace = true,
            '}' => in_brace = false,
            _ if !in_angle && !in_brace => out.push(ch),
            _ => {}
        }
    }
    out.replace("\\N", "\n").replace("\\n", "\n")
}

/// Parses `.srt`, `.vtt`, or `.ass/.ssa` subtitle text into sorted [`SubtitleCue`]s.
pub fn parse_subtitles(raw: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let trimmed = raw.trim_start_matches('\u{feff}');

    if trimmed.contains("[Events]") && trimmed.contains("Dialogue:") {
        for line in trimmed.lines() {
            if let Some(rest) = line.strip_prefix("Dialogue:") {
                let cols: Vec<&str> = rest.splitn(10, ',').collect();
                if cols.len() == 10
                    && let (Some(start_ms), Some(end_ms)) =
                        (parse_hms_ms(cols[1]), parse_hms_ms(cols[2]))
                {
                    let text = strip_tags(cols[9]).trim().to_string();
                    if !text.is_empty() {
                        cues.push(SubtitleCue {
                            start_ms,
                            end_ms,
                            text,
                        });
                    }
                }
            }
        }
    } else {
        for block in trimmed.replace("\r\n", "\n").split("\n\n") {
            let mut lines = block.lines().map(str::trim).filter(|l| !l.is_empty());
            let mut timing = None;
            let mut text_lines = Vec::new();
            for line in &mut lines {
                if let Some((a, b)) = line.split_once("-->") {
                    let b_clean = b.split_whitespace().next().unwrap_or("");
                    if let (Some(start_ms), Some(end_ms)) = (parse_hms_ms(a), parse_hms_ms(b_clean))
                    {
                        timing = Some((start_ms, end_ms));
                        break;
                    }
                }
            }
            if let Some((start_ms, end_ms)) = timing {
                for l in lines {
                    text_lines.push(strip_tags(l));
                }
                let text = text_lines.join("\n").trim().to_string();
                if !text.is_empty() {
                    cues.push(SubtitleCue {
                        start_ms,
                        end_ms,
                        text,
                    });
                }
            }
        }
    }

    cues.sort_by_key(|c| c.start_ms);
    cues
}

/// Returns all active subtitle cues at `position_ms` adjusted by `delay_ms`.
/// Positive `delay_ms` delays subtitles (they appear later), matching VLC/MPV & v1.2.1.
pub fn active_subtitle(cues: &[SubtitleCue], position_ms: i64, delay_ms: i64) -> Option<String> {
    let t = position_ms - delay_ms;
    let mut matched = Vec::new();
    for c in cues {
        if t >= c.start_ms && t <= c.end_ms {
            matched.push(c.text.as_str());
        } else if c.start_ms > t {
            break;
        }
    }
    if matched.is_empty() {
        None
    } else {
        Some(matched.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_and_matches_delay_and_overlapping_cues() {
        let srt = "1\n00:00:01,500 --> 00:00:04,000\nXin chào <i>MinPlayer</i>!\n\n2\n00:00:02,000 --> 00:00:03,500\nHội thoại song song\n\n3\n00:00:05,000 --> 00:00:07,250\nCực quang xanh\n";
        let cues = parse_subtitles(srt);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].text, "Xin chào MinPlayer!");
        assert_eq!(
            active_subtitle(&cues, 2500, 0).as_deref(),
            Some("Xin chào MinPlayer!\nHội thoại song song")
        );
        // Positive delay +300ms delays cue 3 (starts at 5000ms) until position_ms = 5300ms
        assert_eq!(active_subtitle(&cues, 5100, 300), None);
        assert_eq!(
            active_subtitle(&cues, 5300, 300).as_deref(),
            Some("Cực quang xanh")
        );
        // Negative delay -300ms shows cue 3 earlier at 4800ms
        assert_eq!(
            active_subtitle(&cues, 4800, -300).as_deref(),
            Some("Cực quang xanh")
        );
        assert_eq!(active_subtitle(&cues, 4500, 0), None);
    }

    #[test]
    fn parses_ass_dialogue() {
        let ass = "[Events]\nDialogue: 0,0:00:10.00,0:00:12.50,Default,,0,0,0,,{\\an8}Dòng 1\\NDòng 2\n";
        let cues = parse_subtitles(ass);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].text, "Dòng 1\nDòng 2");
    }

    #[test]
    fn decodes_utf16_le_bom_srt_cleanly() {
        let raw = "1\r\n00:00:02,000 --> 00:00:04,500\r\nPhụ đề UTF-16 Tiếng Việt\r\n";
        let mut bytes = vec![0xFFu8, 0xFEu8];
        for u in raw.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let decoded = minplayer_core::media::decode_text_bytes(&bytes);
        let cues = parse_subtitles(&decoded);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].text, "Phụ đề UTF-16 Tiếng Việt");
        assert_eq!(
            active_subtitle(&cues, 3000, 0).as_deref(),
            Some("Phụ đề UTF-16 Tiếng Việt")
        );
    }
}
