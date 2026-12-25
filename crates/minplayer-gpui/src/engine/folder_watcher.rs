//! Debounced Recursive Library Folder Watcher (`notify` v9) for MinPlayer v4.
//!
//! Watches all folders with `watch_enabled = true`, batches rapid filesystem events
//! (1.5s debounce), indexes new/modified audio/video files, re-indexes parent media when
//! sidecar `.srt`/`.ass`/`.vtt`/`.lrc` files change, and prunes deleted files cleanly.

use minplayer_core::db::Database;
use minplayer_core::media::cleanup_cached_media_files;
use minplayer_core::media::ffmpeg::FfmpegToolkit;
use minplayer_core::media::scanner::{
    classify_extension, index_single_file_with_id, is_sidecar_extension,
};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct WatcherUpdate {
    pub added_or_updated: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchedFileKind {
    Media,
    Sidecar,
    Ignored,
}

pub fn classify_watched_path(path: &Path) -> WatchedFileKind {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return WatchedFileKind::Ignored;
    };
    if classify_extension(ext).is_some() {
        WatchedFileKind::Media
    } else if is_sidecar_extension(ext) {
        WatchedFileKind::Sidecar
    } else {
        WatchedFileKind::Ignored
    }
}

pub struct FolderWatcher {
    stop_flag: Arc<AtomicBool>,
    _watcher: Option<RecommendedWatcher>,
    worker: Option<JoinHandle<()>>,
    update_rx: Receiver<WatcherUpdate>,
    watched_roots: Vec<(PathBuf, String)>,
}

impl Drop for FolderWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

impl FolderWatcher {
    pub fn new_inactive() -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            stop_flag: Arc::new(AtomicBool::new(true)),
            _watcher: None,
            worker: None,
            update_rx: rx,
            watched_roots: Vec::new(),
        }
    }

    pub fn start(
        folders: Vec<(PathBuf, String)>,
        db: Database,
        ffmpeg: Arc<RwLock<FfmpegToolkit>>,
        cache_dir: PathBuf,
    ) -> Self {
        let valid_folders: Vec<(PathBuf, String)> =
            folders.into_iter().filter(|(p, _)| p.is_dir()).collect();
        if valid_folders.is_empty() {
            return Self::new_inactive();
        }

        let (raw_tx, raw_rx) = mpsc::channel::<(PathBuf, bool)>();
        let (update_tx, update_rx) = mpsc::channel::<WatcherUpdate>();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let mut watcher = match notify::recommended_watcher(move |res: Result<Event, _>| {
            if let Ok(ev) = res {
                let maybe_dir_change = matches!(
                    ev.kind,
                    notify::EventKind::Remove(_) | notify::EventKind::Modify(notify::event::ModifyKind::Name(_))
                );
                for path in ev.paths {
                    let kind = classify_watched_path(&path);
                    if kind != WatchedFileKind::Ignored {
                        let _ = raw_tx.send((path, false));
                    } else if maybe_dir_change && path.extension().is_none() {
                        // A directory may have been deleted or renamed -> schedule prune pass
                        let _ = raw_tx.send((path, true));
                    }
                }
            }
        }) {
            Ok(w) => w,
            Err(_) => return Self::new_inactive(),
        };

        let mut active_roots = Vec::new();
        for (dir, kind) in valid_folders {
            if watcher.watch(&dir, RecursiveMode::Recursive).is_ok() {
                active_roots.push((dir, kind));
            }
        }
        if active_roots.is_empty() {
            return Self::new_inactive();
        }

        let stop_bg = stop_flag.clone();
        let roots_bg = active_roots.clone();
        let worker = std::thread::Builder::new()
            .name("minplayer-folder-watcher".into())
            .spawn(move || {
                run_debounce_worker(raw_rx, update_tx, db, ffmpeg, cache_dir, roots_bg, stop_bg);
            })
            .ok();

        Self {
            stop_flag,
            _watcher: Some(watcher),
            worker,
            update_rx,
            watched_roots: active_roots,
        }
    }

    pub fn is_active(&self) -> bool {
        self._watcher.is_some() && !self.watched_roots.is_empty()
    }

    pub fn watched_count(&self) -> usize {
        self.watched_roots.len()
    }

    pub fn drain_updates(&self) -> Vec<WatcherUpdate> {
        let mut out = Vec::new();
        while let Ok(ev) = self.update_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        self._watcher = None;
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

fn run_debounce_worker(
    raw_rx: Receiver<(PathBuf, bool)>,
    update_tx: Sender<WatcherUpdate>,
    db: Database,
    ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    cache_dir: PathBuf,
    watched_roots: Vec<(PathBuf, String)>,
    stop: Arc<AtomicBool>,
) {
    let mut pending = HashSet::<PathBuf>::new();
    let mut needs_prune = false;
    let mut last_event_at: Option<Instant> = None;

    while !stop.load(Ordering::Relaxed) {
        match raw_rx.recv_timeout(Duration::from_millis(250)) {
            Ok((p, is_dir_prune)) => {
                if is_dir_prune {
                    needs_prune = true;
                } else {
                    pending.insert(p);
                }
                last_event_at = Some(Instant::now());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if let Some(last) = last_event_at
            && last.elapsed() >= Duration::from_millis(1400)
            && (!pending.is_empty() || needs_prune)
        {
            let batch: Vec<PathBuf> = pending.drain().collect();
            let do_prune = needs_prune;
            needs_prune = false;
            last_event_at = None;
            let mut update =
                process_changed_paths_with_roots(&batch, &watched_roots, &db, &ffmpeg, &cache_dir);
            if do_prune {
                for (root, _) in &watched_roots {
                    let root_str = root.to_string_lossy().to_string();
                    if let Ok(pruned) = db.prune_missing_files_in_folder(&root_str) {
                        for (mid, art) in pruned {
                            cleanup_cached_media_files(&cache_dir, &mid, art.as_deref());
                            update.removed += 1;
                        }
                    }
                }
            }
            if update.added_or_updated > 0 || update.removed > 0 {
                let _ = update_tx.send(update);
            }
        }
    }
}

fn allows_media_type(path: &Path, roots: &[(PathBuf, String)]) -> bool {
    if roots.is_empty() {
        return true;
    }
    let Some(mt) = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(classify_extension)
    else {
        return false;
    };
    let matched_kind = roots
        .iter()
        .find(|(root, _)| path.starts_with(root))
        .map(|(_, k)| k.as_str())
        .unwrap_or("mixed");
    match matched_kind {
        "music" => mt == "audio",
        "video" => mt == "video",
        _ => true,
    }
}

#[cfg(test)]
pub fn process_changed_paths(
    paths: &[PathBuf],
    db: &Database,
    ffmpeg: &Arc<RwLock<FfmpegToolkit>>,
    cache_dir: &Path,
) -> WatcherUpdate {
    process_changed_paths_with_roots(paths, &[], db, ffmpeg, cache_dir)
}

pub fn process_changed_paths_with_roots(
    paths: &[PathBuf],
    watched_roots: &[(PathBuf, String)],
    db: &Database,
    ffmpeg: &Arc<RwLock<FfmpegToolkit>>,
    cache_dir: &Path,
) -> WatcherUpdate {
    let Ok(ff_guard) = ffmpeg.read() else {
        return WatcherUpdate {
            added_or_updated: 0,
            removed: 0,
        };
    };

    let mut media_targets = HashSet::<PathBuf>::new();
    for p in paths {
        match classify_watched_path(p) {
            WatchedFileKind::Media => {
                media_targets.insert(p.clone());
            }
            WatchedFileKind::Sidecar => {
                // Re-index matching sibling media files in the same directory
                if let Some(parent) = p.parent()
                    && let Ok(entries) = std::fs::read_dir(parent)
                {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    for entry in entries.flatten() {
                        let ep = entry.path();
                        if classify_watched_path(&ep) == WatchedFileKind::Media {
                            let estem = ep
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_lowercase();
                            if !stem.is_empty() && (stem == estem || stem.starts_with(&format!("{estem}."))) {
                                media_targets.insert(ep);
                            }
                        }
                    }
                }
            }
            WatchedFileKind::Ignored => {}
        }
    }

    let mut added_or_updated = 0usize;
    let mut removed = 0usize;

    for target in media_targets {
        let path_str = target.to_string_lossy().to_string();
        if target.is_file() {
            if !allows_media_type(&target, watched_roots) {
                continue;
            }
            let existing_id = db.get_media_id_by_path(&path_str).ok().flatten();
            if let Some(item) =
                index_single_file_with_id(&target, &ff_guard, cache_dir, existing_id.as_deref())
                && db.upsert_media_item(&item).is_ok()
            {
                added_or_updated += 1;
            }
        } else if let Ok(Some((mid, art))) = db.delete_media_by_path(&path_str) {
            cleanup_cached_media_files(cache_dir, &mid, art.as_deref());
            removed += 1;
        }
    }

    WatcherUpdate {
        added_or_updated,
        removed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_media_sidecar_and_ignored_paths() {
        assert_eq!(classify_watched_path(Path::new("song.flac")), WatchedFileKind::Media);
        assert_eq!(classify_watched_path(Path::new("movie.mkv")), WatchedFileKind::Media);
        assert_eq!(classify_watched_path(Path::new("movie.vi.srt")), WatchedFileKind::Sidecar);
        assert_eq!(classify_watched_path(Path::new("song.lrc")), WatchedFileKind::Sidecar);
        assert_eq!(classify_watched_path(Path::new("notes.txt")), WatchedFileKind::Ignored);
    }

    #[test]
    fn process_changed_paths_indexes_added_and_prunes_deleted_media() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_watch_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let dir = tmp.join("lib");
        let cache = tmp.join("cache");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&cache).unwrap();

        // Create tiny valid 0.1s WAV file
        let sr: u32 = 44_100;
        let data_bytes: u32 = (sr / 10) * 4;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(44 + data_bytes as usize, 0u8);

        let wav_path = dir.join("live_added.wav");
        std::fs::write(&wav_path, &wav).unwrap();

        let db = Database::open(tmp.join("watch_test.db")).unwrap();
        let ff = Arc::new(RwLock::new(FfmpegToolkit {
            ffmpeg_bin: "ffmpeg".into(),
            ffprobe_bin: "ffprobe".into(),
            available: false,
            version: None,
        }));

        let u1 = process_changed_paths(std::slice::from_ref(&wav_path), &db, &ff, &cache);
        assert_eq!(u1.added_or_updated, 1);
        assert_eq!(u1.removed, 0);
        assert_eq!(db.get_all_media(None).unwrap().len(), 1);

        // Delete file -> watcher prunes it from DB cleanly
        std::fs::remove_file(&wav_path).unwrap();
        let u2 = process_changed_paths(&[wav_path], &db, &ff, &cache);
        assert_eq!(u2.removed, 1);
        assert!(db.get_all_media(None).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
