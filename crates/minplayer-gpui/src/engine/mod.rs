//! Native In-Process Engine Suite for MinPlayer v4 Phase 3:
//! - `dsp_eq`: 10-band RBJ Peaking Biquad EQ + smooth volume/mute + soft limiter
//! - `audio_engine`: Pure Rust WASAPI Render (`IAudioRenderClient`) + FFmpeg PCM pipe + Master Clock
//! - `video_engine`: FFmpeg BGRA pipe + Audio-Clock frame sync + GPUI DirectX 11 canvas + Storyboard slicer
//! - `smtc`: Windows 11 native `SystemMediaTransportControls` (WinRT COM Interop)
//! - `folder_watcher`: Debounced `notify` v9 recursive library folder watcher

pub mod audio_engine;
pub mod dsp_eq;
pub mod folder_watcher;
pub mod smtc;
pub mod video_engine;
