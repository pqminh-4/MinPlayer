use crate::db::Database;
use crate::media::cleanup_cached_media_files;
use crate::media::ffmpeg::FfmpegToolkit;
use crate::media::path_utils::{canonical_path_key, is_path_in_folder, normalize_path};
use crate::media::scanner::{classify_extension, index_single_file_with_id, is_sidecar_extension};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub struct LibraryWatcher {
    inner: Mutex<Option<RecommendedWatcher>>,
    folder_kinds: Arc<RwLock<HashMap<String, (PathBuf, String)>>>,
}

impl LibraryWatcher {
    pub fn start(
        app: AppHandle,
        db: Database,
        ffmpeg: Arc<RwLock<FfmpegToolkit>>,
        cache_dir: PathBuf,
    ) -> Self {
        let folder_kinds: Arc<RwLock<HashMap<String, (PathBuf, String)>>> =
            Arc::new(RwLock::new(HashMap::new()));

        let (tx, rx) = mpsc::channel::<PathBuf>();

        // Dedicated background debouncer thread: settles rapid write bursts (800ms) off the OS notify thread
        let db_bg = db.clone();
        let ff_bg = ffmpeg.clone();
        let cache_bg = cache_dir.clone();
        let kinds_bg = folder_kinds.clone();
        let app_bg = app.clone();

        std::thread::spawn(move || {
            let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
            let settle = Duration::from_millis(800);

            loop {
                match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(path) => {
                        pending.insert(path, Instant::now());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                let now = Instant::now();
                let ready: Vec<PathBuf> = pending
                    .iter()
                    .filter(|(_, ts)| now.duration_since(**ts) >= settle)
                    .map(|(p, _)| p.clone())
                    .collect();

                if ready.is_empty() {
                    continue;
                }

                let mut changed = false;
                for path in ready {
                    pending.remove(&path);
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();

                    // Sidecar subtitle/lyrics created or changed -> refresh sibling media item(s)
                    if is_sidecar_extension(&ext) {
                        if let Some(parent) = path.parent() {
                            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                                let stem_low = stem.to_lowercase();
                                if let Ok(entries) = std::fs::read_dir(parent) {
                                    for entry in entries.flatten() {
                                        let sibling = entry.path();
                                        if !sibling.is_file() {
                                            continue;
                                        }
                                        let s_ext = sibling
                                            .extension()
                                            .and_then(|e| e.to_str())
                                            .unwrap_or("");
                                        if classify_extension(s_ext).is_none() {
                                            continue;
                                        }
                                        let s_stem = sibling
                                            .file_stem()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("")
                                            .to_lowercase();
                                        if !s_stem.is_empty()
                                            && (stem_low == s_stem
                                                || stem_low.starts_with(&format!("{s_stem}.")))
                                        {
                                            let s_str = normalize_path(&sibling.to_string_lossy());
                                            let existing_id =
                                                db_bg.get_media_id_by_path(&s_str).ok().flatten();
                                            let ff = ff_bg
                                                .read()
                                                .unwrap_or_else(|e| e.into_inner())
                                                .clone();
                                            if let Some(item) = index_single_file_with_id(
                                                &sibling,
                                                &ff,
                                                &cache_bg,
                                                existing_id.as_deref(),
                                            ) {
                                                if db_bg.upsert_media_item(&item).is_ok() {
                                                    changed = true;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        continue;
                    }

                    let Some(mt) = classify_extension(&ext) else {
                        continue;
                    };

                    let path_str = normalize_path(&path.to_string_lossy());
                    if !path.exists() {
                        // Deleted or moved out -> remove from DB & clean cached files
                        if let Ok(Some((mid, art))) = db_bg.delete_media_by_path(&path_str) {
                            cleanup_cached_media_files(&cache_bg, &mid, art.as_deref());
                            changed = true;
                        }
                        continue;
                    }

                    if !path.is_file() {
                        continue;
                    }

                    // Respect watched folder kind ("music" | "video" | "mixed") case-insensitively on Windows
                    let allowed = {
                        let map = kinds_bg.read().unwrap_or_else(|e| e.into_inner());
                        let matched_kind = map
                            .values()
                            .filter(|(dir, _)| {
                                is_path_in_folder(&path_str, &dir.to_string_lossy())
                            })
                            .max_by_key(|(dir, _)| dir.as_os_str().len())
                            .map(|(_, k)| k.as_str());
                        match matched_kind {
                            Some("music") => mt == "audio",
                            Some("video") => mt == "video",
                            _ => true,
                        }
                    };
                    if !allowed {
                        continue;
                    }

                    let existing_id = db_bg.get_media_id_by_path(&path_str).ok().flatten();
                    let ff = ff_bg.read().unwrap_or_else(|e| e.into_inner()).clone();
                    if let Some(item) =
                        index_single_file_with_id(&path, &ff, &cache_bg, existing_id.as_deref())
                    {
                        if db_bg.upsert_media_item(&item).is_ok() {
                            changed = true;
                        }
                    }
                }

                if changed {
                    let _ = app_bg.emit("library-updated", ());
                }
            }
        });

        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(ev) = res else { return };
            let relevant = matches!(
                ev.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            );
            if !relevant {
                return;
            }
            for path in ev.paths {
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if classify_extension(ext).is_some() || is_sidecar_extension(ext) {
                    let _ = tx.send(path);
                }
            }
        })
        .ok();

        let lw = Self {
            inner: Mutex::new(watcher),
            folder_kinds,
        };

        if let Ok(folders) = db.list_folders() {
            for f in folders {
                if f.watch_enabled {
                    lw.watch_path(PathBuf::from(f.path), f.kind);
                }
            }
        }
        lw
    }

    pub fn watch_path(&self, path: PathBuf, kind: String) {
        if !path.exists() {
            return;
        }
        let key = canonical_path_key(&path.to_string_lossy());
        {
            let mut kinds = self
                .folder_kinds
                .write()
                .unwrap_or_else(|e| e.into_inner());
            kinds.insert(key, (path.clone(), kind));
        }
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(ref mut w) = *guard {
                let _ = w.watch(&path, RecursiveMode::Recursive);
            }
        }
    }

    pub fn unwatch_path(&self, path: &Path) {
        let key = canonical_path_key(&path.to_string_lossy());
        let removed_path = {
            let mut kinds = self
                .folder_kinds
                .write()
                .unwrap_or_else(|e| e.into_inner());
            kinds.remove(&key).map(|(p, _)| p)
        };
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(ref mut w) = *guard {
                let _ = w.unwatch(removed_path.as_deref().unwrap_or(path));
            }
        }
    }
}
