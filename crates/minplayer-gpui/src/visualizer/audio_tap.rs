//! Real-time Direct Internal PCM + Windows WASAPI Loopback audio tap feeding a stereo ring buffer.
//!
//! Prioritizes pre-fader/post-EQ stereo PCM pushed directly from `AudioEngine` (0ms drift,
//! unaffected by app volume/mute), with automatic fallback to Windows WASAPI Loopback capture.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

pub const RING_CAPACITY: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapStatus {
    DirectEngine,
    LiveWasapi,
    Reconnecting,
    IdleFallback,
}

impl TapStatus {
    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::DirectEngine, true) => "Engine FFT Thực",
            (Self::DirectEngine, false) => "Direct Engine FFT",
            (Self::LiveWasapi, true) => "WASAPI FFT Thực",
            (Self::LiveWasapi, false) => "Live WASAPI FFT",
            (Self::Reconnecting, true) => "Đang kết nối âm thanh...",
            (Self::Reconnecting, false) => "Reconnecting Audio...",
            (Self::IdleFallback, true) => "Chế độ Nghỉ",
            (Self::IdleFallback, false) => "Ambient Idle",
        }
    }
}

struct PcmRingBuffer {
    left: [f32; RING_CAPACITY],
    right: [f32; RING_CAPACITY],
    write_pos: usize,
    total_written: u64,
    sample_rate: u32,
    status: TapStatus,
    last_signal_at: Option<Instant>,
    last_internal_at: Option<Instant>,
    recent_rms: f32,
}

impl Default for PcmRingBuffer {
    fn default() -> Self {
        Self {
            left: [0.0; RING_CAPACITY],
            right: [0.0; RING_CAPACITY],
            write_pos: 0,
            total_written: 0,
            sample_rate: 48_000,
            status: TapStatus::IdleFallback,
            last_signal_at: None,
            last_internal_at: None,
            recent_rms: 0.0,
        }
    }
}

impl PcmRingBuffer {
    fn push_interleaved_stereo(&mut self, left_samples: &[f32], right_samples: &[f32], sr: u32) {
        let len = left_samples.len().min(right_samples.len());
        if len == 0 {
            return;
        }
        self.sample_rate = sr.max(8_000);
        let mut sum_sq = 0.0f32;
        for i in 0..len {
            let l = left_samples[i].clamp(-2.0, 2.0);
            let r = right_samples[i].clamp(-2.0, 2.0);
            self.left[self.write_pos] = l;
            self.right[self.write_pos] = r;
            self.write_pos = (self.write_pos + 1) & (RING_CAPACITY - 1);
            sum_sq += 0.5 * (l * l + r * r);
        }
        self.total_written = self.total_written.wrapping_add(len as u64);
        let rms = (sum_sq / len as f32).sqrt();
        self.recent_rms = self.recent_rms * 0.55 + rms * 0.45;
        if rms > 0.00045 {
            self.last_signal_at = Some(Instant::now());
        }
    }

    fn read_latest(&self, out_l: &mut [f32], out_r: &mut [f32]) -> (u32, TapStatus, bool) {
        let n = out_l.len().min(out_r.len()).min(RING_CAPACITY);
        let start = (self.write_pos + RING_CAPACITY - n) & (RING_CAPACITY - 1);
        for i in 0..n {
            let idx = (start + i) & (RING_CAPACITY - 1);
            out_l[i] = self.left[idx];
            out_r[i] = self.right[idx];
        }
        let has_live_signal = self
            .last_signal_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(650));
        let eff_status = if self
            .last_internal_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(450))
        {
            TapStatus::DirectEngine
        } else {
            self.status
        };
        (self.sample_rate, eff_status, has_live_signal)
    }
}

#[derive(Clone)]
pub struct AudioTap {
    ring: Arc<Mutex<PcmRingBuffer>>,
    stop_flag: Arc<AtomicBool>,
    _thread: Arc<Option<std::thread::JoinHandle<()>>>,
}

impl Drop for AudioTap {
    fn drop(&mut self) {
        if Arc::strong_count(&self.stop_flag) == 1 {
            self.stop_flag.store(true, Ordering::Relaxed);
        }
    }
}

impl AudioTap {
    /// Starts the real-time Windows WASAPI Loopback capture thread (fallback when internal engine is idle).
    pub fn start_live() -> Self {
        let ring = Arc::new(Mutex::new(PcmRingBuffer::default()));
        let stop_flag = Arc::new(AtomicBool::new(false));

        #[cfg(target_os = "windows")]
        let thread = {
            let ring_bg = ring.clone();
            let stop_bg = stop_flag.clone();
            std::thread::Builder::new()
                .name("minplayer-wasapi-tap".into())
                .spawn(move || {
                    win_wasapi::run_loopback_loop(ring_bg, stop_bg);
                })
                .ok()
        };

        #[cfg(not(target_os = "windows"))]
        let thread = None;

        Self {
            ring,
            stop_flag,
            _thread: Arc::new(thread),
        }
    }

    /// Creates a passive ring buffer tap with no hardware thread (ideal for unit tests & smoke tests).
    #[cfg(test)]
    pub fn new_passive() -> Self {
        Self {
            ring: Arc::new(Mutex::new(PcmRingBuffer::default())),
            stop_flag: Arc::new(AtomicBool::new(true)),
            _thread: Arc::new(None),
        }
    }

    /// Feeds direct pre-fader/post-EQ stereo PCM directly from MinPlayer's internal WASAPI AudioEngine
    /// (zero drift, unaffected by volume/mute, isolated from other desktop apps).
    pub fn push_internal_pcm(&self, left: &[f32], right: &[f32], sample_rate: u32) {
        if let Ok(mut guard) = self.ring.lock() {
            guard.status = TapStatus::DirectEngine;
            guard.last_internal_at = Some(Instant::now());
            guard.push_interleaved_stereo(left, right, sample_rate);
        }
    }

    /// Manually injects stereo PCM samples (used in deterministic DSP unit tests).
    #[cfg(test)]
    pub fn push_samples(&self, left: &[f32], right: &[f32], sample_rate: u32) {
        if let Ok(mut guard) = self.ring.lock() {
            guard.status = TapStatus::LiveWasapi;
            guard.push_interleaved_stereo(left, right, sample_rate);
        }
    }

    /// Copies the latest `out_l.len()` stereo samples out of the ring buffer without allocation.
    pub fn copy_latest(&self, out_l: &mut [f32], out_r: &mut [f32]) -> (u32, TapStatus, bool) {
        if let Ok(guard) = self.ring.lock() {
            guard.read_latest(out_l, out_r)
        } else {
            out_l.fill(0.0);
            out_r.fill(0.0);
            (48_000, TapStatus::IdleFallback, false)
        }
    }
}

#[cfg(target_os = "windows")]
mod win_wasapi {
    use super::{PcmRingBuffer, TapStatus};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Duration;
    use windows::Win32::Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    };

    const WAVE_FORMAT_PCM_TAG: u16 = 1;
    const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
    const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;

    #[derive(Clone, Copy)]
    enum SampleFormat {
        Float32,
        Int16,
        Int24,
        Int32,
    }

    pub fn run_loopback_loop(ring: Arc<Mutex<PcmRingBuffer>>, stop: Arc<AtomicBool>) {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();

            let mut scratch_l = Vec::<f32>::with_capacity(2048);
            let mut scratch_r = Vec::<f32>::with_capacity(2048);

            while !stop.load(Ordering::Relaxed) {
                if let Ok(mut g) = ring.lock() {
                    g.status = TapStatus::Reconnecting;
                }
                match capture_session(&ring, &stop, &mut scratch_l, &mut scratch_r) {
                    Ok(()) => break,
                    Err(e) => {
                        if let Ok(mut g) = ring.lock() {
                            g.status = if e.code() == AUDCLNT_E_DEVICE_INVALIDATED {
                                TapStatus::Reconnecting
                            } else {
                                TapStatus::IdleFallback
                            };
                        }
                        // Back off cleanly before re-opening default output device
                        for _ in 0..8 {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            }

            if should_uninit {
                CoUninitialize();
            }
        }
    }

    unsafe fn detect_format(pwfx: *const WAVEFORMATEX) -> Option<(u32, usize, SampleFormat)> {
        let wf = unsafe { *pwfx };
        let sr = wf.nSamplesPerSec;
        let channels = (wf.nChannels as usize).max(1);
        let bits = wf.wBitsPerSample;
        let tag = wf.wFormatTag;

        let is_float = if tag == WAVE_FORMAT_IEEE_FLOAT_TAG {
            true
        } else if tag == WAVE_FORMAT_EXTENSIBLE_TAG && wf.cbSize >= 22 {
            let ext = unsafe { &*(pwfx as *const WAVEFORMATEXTENSIBLE) };
            let sub = unsafe { std::ptr::addr_of!(ext.SubFormat).read_unaligned() };
            sub.data1 == 3
        } else {
            false
        };

        let is_pcm = if tag == WAVE_FORMAT_PCM_TAG {
            true
        } else if tag == WAVE_FORMAT_EXTENSIBLE_TAG && wf.cbSize >= 22 {
            let ext = unsafe { &*(pwfx as *const WAVEFORMATEXTENSIBLE) };
            let sub = unsafe { std::ptr::addr_of!(ext.SubFormat).read_unaligned() };
            sub.data1 == 1
        } else {
            false
        };

        let fmt = if is_float && bits == 32 {
            SampleFormat::Float32
        } else if is_pcm && bits == 16 {
            SampleFormat::Int16
        } else if is_pcm && bits == 24 {
            SampleFormat::Int24
        } else if is_pcm && bits == 32 {
            SampleFormat::Int32
        } else {
            return None;
        };

        Some((sr, channels, fmt))
    }

    unsafe fn capture_session(
        ring: &Arc<Mutex<PcmRingBuffer>>,
        stop: &Arc<AtomicBool>,
        scratch_l: &mut Vec<f32>,
        scratch_r: &mut Vec<f32>,
    ) -> windows::core::Result<()> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
        let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };

        let pwfx = unsafe { audio_client.GetMixFormat()? };
        let parsed = unsafe { detect_format(pwfx) };
        let (sample_rate, channels, fmt) = match parsed {
            Some(v) => v,
            None => {
                unsafe { CoTaskMemFree(Some(pwfx as *const _)) };
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_FAIL,
                ));
            }
        };

        // 100ms shared-mode loopback buffer (100-ns units -> 1_000_000 = 100ms)
        let init_res = unsafe {
            audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                1_000_000,
                0,
                pwfx,
                None,
            )
        };
        unsafe { CoTaskMemFree(Some(pwfx as *const _)) };
        init_res?;

        let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService()? };
        unsafe { audio_client.Start()? };

        if let Ok(mut g) = ring.lock() {
            g.status = TapStatus::LiveWasapi;
            g.sample_rate = sample_rate;
        }

        while !stop.load(Ordering::Relaxed) {
            let mut packet_frames = unsafe { capture_client.GetNextPacketSize()? };
            if packet_frames == 0 {
                std::thread::sleep(Duration::from_millis(8));
                continue;
            }

            while packet_frames > 0 && !stop.load(Ordering::Relaxed) {
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames: u32 = 0;
                let mut flags: u32 = 0;

                unsafe {
                    capture_client.GetBuffer(
                        &mut data_ptr,
                        &mut num_frames,
                        &mut flags,
                        None,
                        None,
                    )?;
                }

                let frames = num_frames as usize;
                scratch_l.clear();
                scratch_r.clear();
                scratch_l.reserve(frames);
                scratch_r.reserve(frames);

                let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null();
                if silent {
                    scratch_l.resize(frames, 0.0);
                    scratch_r.resize(frames, 0.0);
                } else {
                    unsafe {
                        decode_frames(data_ptr, frames, channels, fmt, scratch_l, scratch_r);
                    }
                }

                let rel_res = unsafe { capture_client.ReleaseBuffer(num_frames) };
                if let Ok(mut g) = ring.lock() {
                    let internal_active = g
                        .last_internal_at
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(450));
                    if !internal_active {
                        g.status = TapStatus::LiveWasapi;
                        g.push_interleaved_stereo(scratch_l, scratch_r, sample_rate);
                    }
                }
                rel_res?;

                packet_frames = unsafe { capture_client.GetNextPacketSize()? };
            }
        }

        let _ = unsafe { audio_client.Stop() };
        Ok(())
    }

    unsafe fn decode_frames(
        ptr: *const u8,
        frames: usize,
        channels: usize,
        fmt: SampleFormat,
        out_l: &mut Vec<f32>,
        out_r: &mut Vec<f32>,
    ) {
        match fmt {
            SampleFormat::Float32 => {
                let samples = unsafe { std::slice::from_raw_parts(ptr as *const f32, frames * channels) };
                for f in 0..frames {
                    let base = f * channels;
                    let l = samples[base];
                    let r = if channels >= 2 { samples[base + 1] } else { l };
                    out_l.push(l);
                    out_r.push(r);
                }
            }
            SampleFormat::Int16 => {
                let samples = unsafe { std::slice::from_raw_parts(ptr as *const i16, frames * channels) };
                const SCALE: f32 = 1.0 / 32768.0;
                for f in 0..frames {
                    let base = f * channels;
                    let l = samples[base] as f32 * SCALE;
                    let r = if channels >= 2 {
                        samples[base + 1] as f32 * SCALE
                    } else {
                        l
                    };
                    out_l.push(l);
                    out_r.push(r);
                }
            }
            SampleFormat::Int24 => {
                let bytes = unsafe { std::slice::from_raw_parts(ptr, frames * channels * 3) };
                const SCALE: f32 = 1.0 / 8_388_608.0;
                let read24 = |off: usize| -> f32 {
                    let b0 = bytes[off] as i32;
                    let b1 = bytes[off + 1] as i32;
                    let b2 = bytes[off + 2] as i8 as i32;
                    ((b2 << 16) | (b1 << 8) | b0) as f32 * SCALE
                };
                for f in 0..frames {
                    let base = f * channels * 3;
                    let l = read24(base);
                    let r = if channels >= 2 {
                        read24(base + 3)
                    } else {
                        l
                    };
                    out_l.push(l);
                    out_r.push(r);
                }
            }
            SampleFormat::Int32 => {
                let samples = unsafe { std::slice::from_raw_parts(ptr as *const i32, frames * channels) };
                const SCALE: f32 = 1.0 / 2_147_483_648.0;
                for f in 0..frames {
                    let base = f * channels;
                    let l = samples[base] as f32 * SCALE;
                    let r = if channels >= 2 {
                        samples[base + 1] as f32 * SCALE
                    } else {
                        l
                    };
                    out_l.push(l);
                    out_r.push(r);
                }
            }
        }
    }
}
