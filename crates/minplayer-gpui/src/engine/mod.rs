//! Native In-Process Engine Suite for MinPlayer v4:
//! - `dsp_eq`: 10-band RBJ Peaking Biquad EQ + Volume Boost (200%) + Balance + Night Mode + Sleep Fade + Soft Limiter
//! - `audio_engine`: Pure Rust WASAPI Render (`IAudioRenderClient`) + Gapless/Crossfade + FFmpeg PCM pipe
//! - `video_engine`: FFmpeg BGRA pipe + Speed-Adaptive FPS + Buffer Pool + GPUI Canvas + Aspect Ratio + Screenshot
//! - `smtc`: Windows 11 native `SystemMediaTransportControls` + Timeline Properties (WinRT COM Interop)
//! - `folder_watcher`: Debounced `notify` v9 recursive library folder watcher respecting folder kinds & dir prunes
//! - `tray`: Native Win32 System Tray icon, bilingual popup menu, Minimize-to-Tray & global `Alt+Shift+M` hotkey
//! - `single_instance`: Win32 Named Mutex + Named Pipe forwarding for Windows Open With

pub mod audio_engine;
pub mod dsp_eq;
pub mod folder_watcher;
pub mod single_instance;
pub mod smtc;
pub mod tray;
pub mod video_engine;

/// Reattaches stdout/stderr to the invoking parent console on Windows release GUI binaries
/// when running headless CLI flags such as `--smoke-test`.
pub fn attach_parent_console_for_cli() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
