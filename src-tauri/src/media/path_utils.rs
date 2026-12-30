//! Consistent Windows/Unicode path normalization & folder boundary checks.

/// Normalize path separators and strip redundant trailing slashes while preserving drive roots (`C:\`).
pub fn normalize_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    #[cfg(target_os = "windows")]
    {
        let mut s = trimmed.replace('/', "\\");
        let is_unc = s.starts_with(r"\\");
        while s.len() > 1 && s.ends_with('\\') {
            // Preserve drive root like "C:\"
            let bytes = s.as_bytes();
            if bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                break;
            }
            // Preserve bare UNC prefix "\\"
            if is_unc && s.len() == 2 {
                break;
            }
            s.pop();
        }
        // Normalize drive letter uppercase (e.g. "d:\music" -> "D:\music") for consistent display
        let bytes = s.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_lowercase() && bytes[1] == b':' {
            let up = (bytes[0] as char).to_ascii_uppercase();
            s = format!("{up}{}", &s[1..]);
        }
        s
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut s = trimmed.to_string();
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
        s
    }
}

/// Canonical comparison key: case-insensitive on Windows, normalized separators.
pub fn canonical_path_key(raw: &str) -> String {
    let norm = normalize_path(raw);
    #[cfg(target_os = "windows")]
    {
        norm.to_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        norm
    }
}

/// Returns true iff `file_path` is equal to `folder_path` or strictly inside `folder_path`
/// respecting directory separator boundaries (`D:\Music` does NOT match `D:\Music2\song.mp3`).
pub fn is_path_in_folder(file_path: &str, folder_path: &str) -> bool {
    let file_key = canonical_path_key(file_path);
    let dir_key = canonical_path_key(folder_path);
    if file_key.is_empty() || dir_key.is_empty() {
        return false;
    }
    if file_key == dir_key {
        return true;
    }
    #[cfg(target_os = "windows")]
    let sep = '\\';
    #[cfg(not(target_os = "windows"))]
    let sep = '/';

    if dir_key.ends_with(sep) {
        file_key.starts_with(&dir_key)
    } else {
        file_key.starts_with(&dir_key)
            && file_key.as_bytes().get(dir_key.len()) == Some(&(sep as u8))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_and_folder_boundary() {
        assert!(is_path_in_folder(r"D:\Music\Album\01.mp3", r"D:\Music"));
        assert!(is_path_in_folder(r"d:/music/Nhạc Việt/bài 1.flac", r"D:\Music\"));
        assert!(!is_path_in_folder(r"D:\Music2\song.mp3", r"D:\Music"));
        assert!(!is_path_in_folder(r"D:\Music Backup\song.mp3", r"D:\Music"));
        assert!(is_path_in_folder(r"D:\song.mp3", r"D:\"));
    }

    #[test]
    fn test_normalize_preserves_drive_root() {
        assert_eq!(normalize_path(r"d:\"), r"D:\");
        assert_eq!(normalize_path(r"d:\Music\\\"), r"D:\Music");
        assert_eq!(canonical_path_key(r"D:\Music\"), canonical_path_key(r"d:/music"));
    }
}
