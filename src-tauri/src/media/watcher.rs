use crate::db::Database;
use crate::media::ffmpeg::FfmpegToolkit;
use crate::media::scanner::{classify_extension, index_single_file};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Emitter};

pub struct LibraryWatcher {
    inner: Mutex<Option<RecommendedWatcher>>,
}

impl LibraryWatcher {
    pub fn start(
        app: AppHandle,
        db: Database,
        ffmpeg: Arc<RwLock<FfmpegToolkit>>,
        cache_dir: PathBuf,
    ) -> Self {
        let db_cb = db.clone();
        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(ev) = res else { return };
            let relevant = matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_));
            if !relevant {
                return;
            }
            let mut changed = false;
            for path in ev.paths {
                if !path.is_file() {
                    continue;
                }
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if classify_extension(ext).is_none() {
                    continue;
                }
                let ff = ffmpeg.read().unwrap().clone();
                if let Some(item) = index_single_file(&path, &ff, &cache_dir) {
                    if db_cb.upsert_media_item(&item).is_ok() {
                        changed = true;
                    }
                }
            }
            if changed {
                let _ = app.emit("library-updated", ());
            }
        })
        .ok();

        let lw = Self {
            inner: Mutex::new(watcher),
        };

        if let Ok(folders) = db.list_folders() {
            for f in folders {
                if f.watch_enabled {
                    lw.watch_path(PathBuf::from(f.path));
                }
            }
        }
        lw
    }

    pub fn watch_path(&self, path: PathBuf) {
        if !path.exists() {
            return;
        }
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(ref mut w) = *guard {
                let _ = w.watch(&path, RecursiveMode::Recursive);
            }
        }
    }
}
