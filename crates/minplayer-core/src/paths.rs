//! Canonical Windows/desktop user-data and cache directory layout for MinPlayer v4,
//! with safe one-time auto-migration from legacy v4.0.0 (`%LOCALAPPDATA%\MinPlayer`)
//! and Tauri v1.x (`%APPDATA%\com.minplayer.aurora`) database locations.

use crate::models::SetupSeedConfig;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Persistent user data directory (`%APPDATA%\MinPlayer`) — strictly separate from the binary install dir.
    pub user_data_dir: PathBuf,
    /// Ephemeral cache directory (`%LOCALAPPDATA%\MinPlayer\cache`) for artwork, extracted subtitles, and storyboards.
    pub cache_dir: PathBuf,
    /// SQLite database file (`<user_data_dir>/minplayer.db`).
    pub db_path: PathBuf,
    /// First-run personalization seed written by `MinPlayerSetup` (`<user_data_dir>/setup-seed.json`).
    pub seed_path: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let user_data_dir = dirs::config_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(std::env::temp_dir)
            .join("MinPlayer");

        let cache_dir = dirs::cache_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(std::env::temp_dir)
            .join("MinPlayer")
            .join("cache");

        let db_path = user_data_dir.join("minplayer.db");
        let seed_path = user_data_dir.join("setup-seed.json");

        Self {
            user_data_dir,
            cache_dir,
            db_path,
            seed_path,
        }
    }

    /// Ensures directories exist and safely copies any legacy SQLite database if the new DB doesn't exist yet.
    /// Returns the legacy DB path that was migrated, if any.
    pub fn prepare_and_migrate(&self) -> Result<Option<PathBuf>, String> {
        std::fs::create_dir_all(&self.user_data_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.cache_dir).map_err(|e| e.to_string())?;

        let mut candidates = Vec::new();
        if let Some(local) = dirs::data_local_dir() {
            let legacy_v4 = local.join("MinPlayer").join("minplayer.db");
            if legacy_v4 != self.db_path {
                candidates.push(legacy_v4);
            }
        }
        if let Some(roaming) = dirs::config_dir() {
            let legacy_tauri = roaming.join("com.minplayer.aurora").join("minplayer.db");
            if legacy_tauri != self.db_path {
                candidates.push(legacy_tauri);
            }
        }

        migrate_legacy_db_into(&self.db_path, &candidates)
    }

    /// Reads and consumes `setup-seed.json` once on first run (also checking legacy Tauri dir fallback).
    pub fn consume_setup_seed(&self) -> Option<SetupSeedConfig> {
        let mut seed_candidates = vec![self.seed_path.clone()];
        if let Some(roaming) = dirs::config_dir() {
            seed_candidates.push(roaming.join("com.minplayer.aurora").join("setup-seed.json"));
        }
        consume_setup_seed_from(&seed_candidates)
    }
}

/// Safely copies the first existing legacy SQLite database (plus `-wal`/`-shm` sidecars) to `target_db`
/// ONLY when `target_db` does not already exist. Original legacy files are preserved intact as backup.
pub fn migrate_legacy_db_into(
    target_db: &Path,
    legacy_candidates: &[PathBuf],
) -> Result<Option<PathBuf>, String> {
    if target_db.exists() {
        return Ok(None);
    }
    if let Some(parent) = target_db.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    for src in legacy_candidates {
        if src == target_db || !src.is_file() {
            continue;
        }
        std::fs::copy(src, target_db)
            .map_err(|e| format!("Failed to migrate legacy DB from {}: {e}", src.display()))?;

        for suffix in ["-wal", "-shm"] {
            let mut src_os = src.as_os_str().to_os_string();
            src_os.push(suffix);
            let src_sidecar = PathBuf::from(src_os);
            if src_sidecar.is_file() {
                let mut dst_os = target_db.as_os_str().to_os_string();
                dst_os.push(suffix);
                let _ = std::fs::copy(&src_sidecar, PathBuf::from(dst_os));
            }
        }
        return Ok(Some(src.clone()));
    }
    Ok(None)
}

pub fn consume_setup_seed_from(candidates: &[PathBuf]) -> Option<SetupSeedConfig> {
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(path)
            && let Ok(seed) = serde_json::from_str::<SetupSeedConfig>(&raw)
        {
            let _ = std::fs::remove_file(path);
            return Some(seed);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_user_data_and_cache_dirs_are_distinct() {
        let p = AppPaths::resolve();
        assert_ne!(p.user_data_dir, p.cache_dir);
        assert!(p.db_path.ends_with("minplayer.db"));
        assert!(p.seed_path.ends_with("setup-seed.json"));
    }

    #[test]
    fn migrates_legacy_db_once_and_never_overwrites_existing_target() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_paths_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let legacy1 = tmp.join("legacy_v4").join("minplayer.db");
        let legacy2 = tmp.join("legacy_tauri").join("minplayer.db");
        let target = tmp.join("roaming").join("MinPlayer").join("minplayer.db");

        std::fs::create_dir_all(legacy1.parent().unwrap()).unwrap();
        std::fs::create_dir_all(legacy2.parent().unwrap()).unwrap();
        std::fs::write(&legacy1, b"LEGACY_V4_DB").unwrap();
        std::fs::write(&legacy2, b"LEGACY_TAURI_DB").unwrap();

        let migrated = migrate_legacy_db_into(&target, &[legacy1.clone(), legacy2.clone()])
            .expect("migrate succeeds");
        assert_eq!(migrated.as_deref(), Some(legacy1.as_path()));
        assert_eq!(std::fs::read(&target).unwrap(), b"LEGACY_V4_DB");
        assert!(legacy1.is_file(), "original legacy DB preserved as backup");

        // Second call must NOT overwrite existing target DB
        std::fs::write(&target, b"NEW_DATA").unwrap();
        let second = migrate_legacy_db_into(&target, &[legacy1.clone(), legacy2.clone()])
            .expect("second migrate no-op");
        assert!(second.is_none());
        assert_eq!(std::fs::read(&target).unwrap(), b"NEW_DATA");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn consumes_setup_seed_once_and_removes_file() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_seed_consume_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let seed_file = tmp.join("setup-seed.json");
        std::fs::write(
            &seed_file,
            r#"{"theme":"obsidian","language":"en","initialFolder":"D:\\Music"}"#,
        )
        .unwrap();

        let consumed = consume_setup_seed_from(std::slice::from_ref(&seed_file))
            .expect("seed parsed");
        assert_eq!(consumed.theme.as_deref(), Some("obsidian"));
        assert_eq!(consumed.language.as_deref(), Some("en"));
        assert_eq!(consumed.initial_folder.as_deref(), Some(r"D:\Music"));
        assert!(!seed_file.exists(), "seed file must be removed after first-run consumption");
        assert!(consume_setup_seed_from(&[seed_file]).is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
