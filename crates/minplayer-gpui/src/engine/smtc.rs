//! Native Windows 10/11 System Media Transport Controls (SMTC) via WinRT COM Interop (`windows` 0.61).
//!
//! Binds directly to MinPlayer's Win32 HWND so hardware keyboard/Bluetooth media keys
//! (Play, Pause, Next, Previous, Stop) and the Windows 11 Quick Settings Media Flyout
//! control playback and display live track title, artist, album, and cover artwork.

use minstudio_gpui::gpui_kit::Window;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtcCommand {
    Play,
    Pause,
    Next,
    Previous,
    Stop,
}

#[derive(Debug, Clone)]
pub struct SmtcMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_video: bool,
    pub artwork_path: Option<String>,
}

/// Normalizes a filesystem path into a canonical Windows backslash path without `\\?\` prefix
/// so WinRT `StorageFile::GetFileFromPathAsync` accepts it reliably.
pub fn normalize_winrt_path(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let abs = std::fs::canonicalize(trimmed)
        .unwrap_or_else(|_| std::path::PathBuf::from(trimmed));
    let mut s = abs.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        s = format!(r"\\{stripped}");
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        s = stripped.to_string();
    }
    Some(s)
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::{SmtcCommand, SmtcMetadata, normalize_winrt_path};
    use minstudio_gpui::gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::path::Path;
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::Sender,
    };
    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    };
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
    use windows::core::{AgileReference, HSTRING, factory};

    pub struct NativeSmtc {
        controls: SystemMediaTransportControls,
        token: i64,
        thumb_gen: Arc<AtomicU64>,
    }

    impl Drop for NativeSmtc {
        fn drop(&mut self) {
            self.thumb_gen.fetch_add(1, Ordering::Relaxed);
            let _ = self.controls.RemoveButtonPressed(self.token);
            let _ = self.controls.SetPlaybackStatus(MediaPlaybackStatus::Closed);
            let _ = self.controls.SetIsEnabled(false);
        }
    }

    impl NativeSmtc {
        pub fn attach(window: &Window, tx: Sender<SmtcCommand>) -> Option<Self> {
            let raw = HasWindowHandle::window_handle(window).ok()?.as_raw();
            let hwnd = match raw {
                RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut core::ffi::c_void),
                _ => return None,
            };

            let interop: ISystemMediaTransportControlsInterop =
                factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()
                    .ok()?;
            let controls: SystemMediaTransportControls =
                unsafe { interop.GetForWindow(hwnd).ok()? };

            let _ = controls.SetIsEnabled(true);
            let _ = controls.SetIsPlayEnabled(true);
            let _ = controls.SetIsPauseEnabled(true);
            let _ = controls.SetIsNextEnabled(true);
            let _ = controls.SetIsPreviousEnabled(true);
            let _ = controls.SetIsStopEnabled(true);
            let _ = controls.SetPlaybackStatus(MediaPlaybackStatus::Stopped);

            let handler = TypedEventHandler::<
                SystemMediaTransportControls,
                SystemMediaTransportControlsButtonPressedEventArgs,
            >::new(move |_sender, args| {
                if let Some(arg) = args.as_ref()
                    && let Ok(btn) = arg.Button()
                {
                    let cmd = match btn {
                        SystemMediaTransportControlsButton::Play => Some(SmtcCommand::Play),
                        SystemMediaTransportControlsButton::Pause => Some(SmtcCommand::Pause),
                        SystemMediaTransportControlsButton::Next => Some(SmtcCommand::Next),
                        SystemMediaTransportControlsButton::Previous => Some(SmtcCommand::Previous),
                        SystemMediaTransportControlsButton::Stop => Some(SmtcCommand::Stop),
                        _ => None,
                    };
                    if let Some(c) = cmd {
                        let _ = tx.send(c);
                    }
                }
                Ok(())
            });

            let token = controls.ButtonPressed(&handler).ok()?;
            Some(Self {
                controls,
                token,
                thumb_gen: Arc::new(AtomicU64::new(0)),
            })
        }

        pub fn set_playback_state(&self, playing: bool, has_item: bool) {
            let status = if !has_item {
                MediaPlaybackStatus::Stopped
            } else if playing {
                MediaPlaybackStatus::Playing
            } else {
                MediaPlaybackStatus::Paused
            };
            let _ = self.controls.SetPlaybackStatus(status);
        }

        pub fn update_timeline(&self, position_ms: i64, duration_ms: i64) {
            if duration_ms <= 0 {
                return;
            }
            if let Ok(props) = SystemMediaTransportControlsTimelineProperties::new() {
                // WinRT TimeSpan is in 100-nanosecond ticks (1 ms = 10_000 ticks)
                let start = TimeSpan { Duration: 0 };
                let end = TimeSpan {
                    Duration: duration_ms.max(0).saturating_mul(10_000),
                };
                let pos = TimeSpan {
                    Duration: position_ms.clamp(0, duration_ms).saturating_mul(10_000),
                };
                let _ = props.SetStartTime(start);
                let _ = props.SetMinSeekTime(start);
                let _ = props.SetEndTime(end);
                let _ = props.SetMaxSeekTime(end);
                let _ = props.SetPosition(pos);
                let _ = self.controls.UpdateTimelineProperties(&props);
            }
        }

        pub fn update_metadata(&self, meta: &SmtcMetadata) {
            let gen_id = self.thumb_gen.fetch_add(1, Ordering::Relaxed) + 1;

            let Ok(updater) = self.controls.DisplayUpdater() else {
                return;
            };
            let _ = updater.ClearAll();
            if meta.is_video {
                let _ = updater.SetType(MediaPlaybackType::Video);
                if let Ok(vp) = updater.VideoProperties() {
                    let _ = vp.SetTitle(&HSTRING::from(&meta.title));
                    let _ = vp.SetSubtitle(&HSTRING::from(&meta.artist));
                }
            } else {
                let _ = updater.SetType(MediaPlaybackType::Music);
                if let Ok(mp) = updater.MusicProperties() {
                    let _ = mp.SetTitle(&HSTRING::from(&meta.title));
                    let _ = mp.SetArtist(&HSTRING::from(&meta.artist));
                    let _ = mp.SetAlbumTitle(&HSTRING::from(&meta.album));
                }
            }
            let _ = updater.Update();

            // Load cover artwork asynchronously on an MTA background thread (never blocks GPUI STA!)
            if let Some(art) = meta.artwork_path.as_deref()
                && Path::new(art).is_file()
                && let Some(win_path) = normalize_winrt_path(art)
                && let Ok(agile) = AgileReference::new(&self.controls)
            {
                let gen_ref = self.thumb_gen.clone();
                let _ = std::thread::Builder::new()
                    .name("minplayer-smtc-thumb".into())
                    .spawn(move || {
                        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                        let should_uninit = hr.is_ok();
                        if gen_ref.load(Ordering::Relaxed) == gen_id
                            && let Ok(op) =
                                StorageFile::GetFileFromPathAsync(&HSTRING::from(&win_path))
                            && let Ok(file) = op.get()
                            && gen_ref.load(Ordering::Relaxed) == gen_id
                            && let Ok(stream_ref) =
                                RandomAccessStreamReference::CreateFromFile(&file)
                            && let Ok(ctrl) = agile.resolve()
                            && let Ok(upd) = ctrl.DisplayUpdater()
                        {
                            let _ = upd.SetThumbnail(&stream_ref);
                            let _ = upd.Update();
                        }
                        if should_uninit {
                            unsafe { CoUninitialize() };
                        }
                    });
            }
        }
    }
}

pub struct SmtcController {
    #[cfg(target_os = "windows")]
    native: Option<win_impl::NativeSmtc>,
    rx: Receiver<SmtcCommand>,
    tx: Sender<SmtcCommand>,
}

impl SmtcController {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            #[cfg(target_os = "windows")]
            native: None,
            rx,
            tx,
        }
    }

    pub fn attach_window(&mut self, window: &Window) -> bool {
        #[cfg(target_os = "windows")]
        {
            if self.native.is_none() {
                self.native = win_impl::NativeSmtc::attach(window, self.tx.clone());
            }
            self.native.is_some()
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (window, &self.tx);
            false
        }
    }

    pub fn is_active(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.native.is_some()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    pub fn set_playback_state(&self, playing: bool, has_item: bool) {
        #[cfg(target_os = "windows")]
        if let Some(n) = &self.native {
            n.set_playback_state(playing, has_item);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (playing, has_item);
    }

    pub fn update_metadata(&self, meta: &SmtcMetadata) {
        #[cfg(target_os = "windows")]
        if let Some(n) = &self.native {
            n.update_metadata(meta);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = meta;
    }

    pub fn update_timeline(&self, position_ms: i64, duration_ms: i64) {
        #[cfg(target_os = "windows")]
        if let Some(n) = &self.native {
            n.update_timeline(position_ms, duration_ms);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (position_ms, duration_ms);
    }

    pub fn drain_commands(&self) -> Vec<SmtcCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.rx.try_recv() {
            out.push(cmd);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smtc_controller_initializes_safely_without_window() {
        let ctrl = SmtcController::new();
        assert!(!ctrl.is_active());
        assert!(ctrl.drain_commands().is_empty());
        ctrl.set_playback_state(true, true);
    }

    #[test]
    fn normalize_winrt_path_converts_slashes_and_strips_extended_prefix() {
        assert_eq!(
            normalize_winrt_path("C:/Users/Test/cover.jpg").as_deref(),
            Some(r"C:\Users\Test\cover.jpg")
        );
        assert_eq!(normalize_winrt_path("   "), None);
    }
}
