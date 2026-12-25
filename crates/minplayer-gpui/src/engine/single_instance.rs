//! Pure Win32 Single-Instance Mutex & Named Pipe IPC for Windows Open With forwarding.
//!
//! Ensures double-clicking media files in Windows Explorer while MinPlayer is already running
//! focuses the existing window and queues/plays those files instead of launching a second instance.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

#[derive(Debug, Clone)]
pub enum SingleInstanceEvent {
    Activate,
    OpenFiles(Vec<PathBuf>),
}

pub struct SingleInstanceGuard {
    rx: Receiver<SingleInstanceEvent>,
    #[cfg(target_os = "windows")]
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(target_os = "windows")]
    _mutex_raw: usize,
    #[cfg(target_os = "windows")]
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SingleInstanceGuard {
    /// Acquires the single-instance lock, or forwards `cli_files` to the running instance and returns `None`.
    pub fn acquire_or_forward(cli_files: &[PathBuf]) -> Option<Self> {
        #[cfg(target_os = "windows")]
        {
            win_impl::acquire_or_forward(cli_files)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = cli_files;
            let (_tx, rx) = std::sync::mpsc::channel();
            Some(Self { rx })
        }
    }

    pub fn drain_events(&self) -> Vec<SingleInstanceEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        self.stop.store(true, Ordering::Relaxed);
        // Unblock ConnectNamedPipe cleanly by touching the pipe once
        win_impl::send_payload_to_pipe("__SHUTDOWN__\n");
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
        if self._mutex_raw != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self._mutex_raw as *mut core::ffi::c_void));
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::{SingleInstanceEvent, SingleInstanceGuard};
    use std::path::PathBuf;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError,
        INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING,
        PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::w;

    const PIPE_NAME: windows::core::PCWSTR = w!(r"\\.\pipe\MinPlayer_SingleInstance_v4");
    const MUTEX_NAME: windows::core::PCWSTR = w!("Local\\MinPlayer_SingleInstance_v4");

    pub fn acquire_or_forward(cli_files: &[PathBuf]) -> Option<SingleInstanceGuard> {
        let handle = unsafe { CreateMutexW(None, false, MUTEX_NAME).ok()? };
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            unsafe {
                let _ = CloseHandle(handle);
            }
            let payload = if cli_files.is_empty() {
                "__ACTIVATE__\n".to_string()
            } else {
                let mut s = String::new();
                for p in cli_files {
                    s.push_str(&p.to_string_lossy());
                    s.push('\n');
                }
                s
            };
            send_payload_to_pipe(&payload);
            return None;
        }

        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        let thread = std::thread::Builder::new()
            .name("minplayer-single-instance".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            PIPE_NAME,
                            PIPE_ACCESS_INBOUND,
                            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                            4,
                            0,
                            8192,
                            0,
                            None,
                        )
                    };
                    if pipe == INVALID_HANDLE_VALUE || pipe.is_invalid() {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        continue;
                    }
                    let connected = unsafe {
                        ConnectNamedPipe(pipe, None).is_ok()
                            || GetLastError() == ERROR_PIPE_CONNECTED
                    };
                    if connected && !stop_bg.load(Ordering::Relaxed) {
                        let mut data = Vec::<u8>::new();
                        let mut buf = [0u8; 2048];
                        loop {
                            let mut read = 0u32;
                            let ok = unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut read), None) };
                            if ok.is_err() || read == 0 {
                                break;
                            }
                            data.extend_from_slice(&buf[..read as usize]);
                            if data.len() > 65_536 {
                                break;
                            }
                        }
                        if let Ok(text) = String::from_utf8(data) {
                            let lines: Vec<&str> = text
                                .lines()
                                .map(str::trim)
                                .filter(|l| !l.is_empty())
                                .collect();
                            if lines.contains(&"__SHUTDOWN__") {
                                // Shutdown wake signal
                            } else {
                                let files: Vec<PathBuf> = lines
                                    .iter()
                                    .filter(|&&l| l != "__ACTIVATE__")
                                    .map(PathBuf::from)
                                    .filter(|p| p.is_file())
                                    .collect();
                                if files.is_empty() {
                                    let _ = tx.send(SingleInstanceEvent::Activate);
                                } else {
                                    let _ = tx.send(SingleInstanceEvent::OpenFiles(files));
                                }
                            }
                        }
                    }
                    unsafe {
                        let _ = DisconnectNamedPipe(pipe);
                        let _ = CloseHandle(pipe);
                    }
                }
            })
            .ok();

        Some(SingleInstanceGuard {
            rx,
            stop,
            _mutex_raw: handle.0 as usize,
            thread,
        })
    }

    pub fn send_payload_to_pipe(payload: &str) {
        let pipe = unsafe {
            CreateFileW(
                PIPE_NAME,
                GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        };
        if let Ok(h) = pipe {
            let mut written = 0u32;
            let _ = unsafe { WriteFile(h, Some(payload.as_bytes()), Some(&mut written), None) };
            let _ = unsafe { CloseHandle(h) };
        }
    }
}
