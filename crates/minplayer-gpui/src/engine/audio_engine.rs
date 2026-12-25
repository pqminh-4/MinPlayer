//! Native In-Process Pure Rust WASAPI Audio Engine (`IAudioRenderClient`) + FFmpeg PCM Decoder Pipe.
//!
//! Replaces external `ffplay` subprocesses with:
//! - Lock-free 0ms realtime 10-Band Biquad EQ, Preamp, Volume, Mute & A-B Loop
//! - Exact sample-accurate Audio Master Clock (`rendered_frames / 48000`)
//! - Direct pre-fader / post-EQ PCM feed into Aurora Visualizer v3 FFT
//! - Automatic Windows audio endpoint recovery on headphone plug/unplug (`AUDCLNT_E_DEVICE_INVALIDATED`)

use super::dsp_eq::RealtimeEqBank;
use crate::visualizer::AudioTap;
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::thread::JoinHandle;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const ENGINE_SAMPLE_RATE: u32 = 48_000;
const RING_MAX_SAMPLES: usize = (ENGINE_SAMPLE_RATE as usize) * 2 * 2 / 5; // ~400ms stereo f32

#[derive(Debug, Clone)]
pub enum AudioEngineEvent {
    TrackEnded,
    NoAudioStream,
    AbLoopTriggered(i64),
    Error(String),
}

/// Shared lock-free control state read directly by the WASAPI render loop at 10ms intervals.
pub struct AudioControl {
    pub eq_enabled: AtomicBool,
    pub eq_gains_tenth_db: [AtomicI32; 10],
    pub preamp_tenth_db: AtomicI32,
    pub volume_x1000: AtomicU32,
    pub muted: AtomicBool,
    pub paused: AtomicBool,
    pub speed_x1000: AtomicU32,
    pub base_position_ms: AtomicI64,
    pub rendered_frames: AtomicU64,
    pub ab_loop_a_ms: AtomicI64,
    pub ab_loop_b_ms: AtomicI64,
}

impl AudioControl {
    pub fn new() -> Self {
        Self {
            eq_enabled: AtomicBool::new(true),
            eq_gains_tenth_db: std::array::from_fn(|_| AtomicI32::new(0)),
            preamp_tenth_db: AtomicI32::new(0),
            volume_x1000: AtomicU32::new(820),
            muted: AtomicBool::new(false),
            paused: AtomicBool::new(true),
            speed_x1000: AtomicU32::new(1000),
            base_position_ms: AtomicI64::new(0),
            rendered_frames: AtomicU64::new(0),
            ab_loop_a_ms: AtomicI64::new(-1),
            ab_loop_b_ms: AtomicI64::new(-1),
        }
    }

    pub fn set_eq(&self, enabled: bool, gains_db: &[f32; 10], preamp_db: f32) {
        self.eq_enabled.store(enabled, Ordering::Relaxed);
        for (i, &g) in gains_db.iter().enumerate() {
            self.eq_gains_tenth_db[i]
                .store((g.clamp(-12.0, 12.0) * 10.0).round() as i32, Ordering::Relaxed);
        }
        self.preamp_tenth_db.store(
            (preamp_db.clamp(-12.0, 12.0) * 10.0).round() as i32,
            Ordering::Relaxed,
        );
    }

    pub fn set_volume_mute(&self, volume: f32, muted: bool) {
        self.volume_x1000.store(
            (volume.clamp(0.0, 1.0) * 1000.0).round() as u32,
            Ordering::Relaxed,
        );
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub fn set_ab_loop(&self, a_ms: Option<i64>, b_ms: Option<i64>) {
        self.ab_loop_a_ms
            .store(a_ms.unwrap_or(-1), Ordering::Relaxed);
        self.ab_loop_b_ms
            .store(b_ms.unwrap_or(-1), Ordering::Relaxed);
    }

    /// Sample-accurate WASAPI Audio Master Clock in milliseconds.
    pub fn current_position_ms(&self) -> i64 {
        let base = self.base_position_ms.load(Ordering::Relaxed);
        let frames = self.rendered_frames.load(Ordering::Relaxed);
        let speed = self.speed_x1000.load(Ordering::Relaxed).max(250) as u64;
        let elapsed_ms = (frames.saturating_mul(speed)) / (ENGINE_SAMPLE_RATE as u64);
        base.saturating_add(elapsed_ms as i64)
    }

    /// Returns `Some(loop_a_ms)` if a valid A-B loop is active and the clock crossed B.
    pub fn check_ab_loop_trigger(&self) -> Option<i64> {
        let a = self.ab_loop_a_ms.load(Ordering::Relaxed);
        let b = self.ab_loop_b_ms.load(Ordering::Relaxed);
        if a >= 0 && b > a + 400 && self.current_position_ms() >= b {
            Some(a)
        } else {
            None
        }
    }

    pub fn read_eq_gains(&self) -> [f32; 10] {
        std::array::from_fn(|i| self.eq_gains_tenth_db[i].load(Ordering::Relaxed) as f32 / 10.0)
    }
}

struct PcmQueue {
    samples: VecDeque<f32>,
    decoder_eof: bool,
    generation: u64,
}

impl Default for PcmQueue {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(RING_MAX_SAMPLES),
            decoder_eof: true,
            generation: 0,
        }
    }
}

pub struct AudioEngine {
    pub control: Arc<AudioControl>,
    queue: Arc<Mutex<PcmQueue>>,
    event_tx: Sender<AudioEngineEvent>,
    event_rx: Receiver<AudioEngineEvent>,
    decoder_stop: Option<Arc<AtomicBool>>,
    decoder_thread: Option<JoinHandle<()>>,
    render_stop: Arc<AtomicBool>,
    render_thread: Option<JoinHandle<()>>,
    generation: u64,
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop_decoder_blocking();
        self.render_stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.render_thread.take() {
            let _ = h.join();
        }
    }
}

impl AudioEngine {
    pub fn new(audio_tap: AudioTap) -> Self {
        let control = Arc::new(AudioControl::new());
        let queue = Arc::new(Mutex::new(PcmQueue::default()));
        let (event_tx, event_rx) = mpsc::channel();
        let render_stop = Arc::new(AtomicBool::new(false));

        #[cfg(target_os = "windows")]
        let render_thread = {
            let ctrl = control.clone();
            let q = queue.clone();
            let tx = event_tx.clone();
            let stop = render_stop.clone();
            std::thread::Builder::new()
                .name("minplayer-wasapi-render".into())
                .spawn(move || {
                    win_wasapi_render::run_render_loop(ctrl, q, audio_tap, tx, stop);
                })
                .ok()
        };

        #[cfg(not(target_os = "windows"))]
        let render_thread = {
            let _ = audio_tap;
            None
        };

        Self {
            control,
            queue,
            event_tx,
            event_rx,
            decoder_stop: None,
            decoder_thread: None,
            render_stop,
            render_thread,
            generation: 0,
        }
    }

    /// Starts decoding `source` from `start_ms` into the live WASAPI render pipeline.
    pub fn start_stream(
        &mut self,
        ffmpeg_bin: &str,
        source: &str,
        start_ms: i64,
        audio_stream_index: Option<usize>,
        speed: f32,
    ) {
        self.stop_decoder_async();
        self.generation = self.generation.wrapping_add(1);
        let stream_gen = self.generation;

        self.control
            .base_position_ms
            .store(start_ms.max(0), Ordering::Relaxed);
        self.control.rendered_frames.store(0, Ordering::Relaxed);
        self.control.speed_x1000.store(
            (speed.clamp(0.5, 2.0) * 1000.0).round() as u32,
            Ordering::Relaxed,
        );
        self.control.paused.store(false, Ordering::Relaxed);

        if let Ok(mut q) = self.queue.lock() {
            q.samples.clear();
            q.decoder_eof = false;
            q.generation = stream_gen;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_bg = stop_flag.clone();
        let queue_bg = self.queue.clone();
        let tx_bg = self.event_tx.clone();
        let ff_bin = ffmpeg_bin.to_string();
        let src = source.to_string();

        let handle = std::thread::Builder::new()
            .name("minplayer-audio-decode".into())
            .spawn(move || {
                run_ffmpeg_audio_decoder(
                    &ff_bin,
                    &src,
                    start_ms.max(0),
                    audio_stream_index,
                    speed,
                    stream_gen,
                    queue_bg,
                    stop_bg,
                    tx_bg,
                );
            })
            .ok();

        self.decoder_stop = Some(stop_flag);
        self.decoder_thread = handle;
    }

    pub fn set_paused(&self, paused: bool) {
        self.control.paused.store(paused, Ordering::Relaxed);
    }

    pub fn stop(&mut self) {
        self.control.paused.store(true, Ordering::Relaxed);
        self.generation = self.generation.wrapping_add(1);
        self.stop_decoder_async();
        if let Ok(mut q) = self.queue.lock() {
            q.generation = self.generation;
            q.samples.clear();
            q.decoder_eof = true;
        }
    }

    pub fn drain_events(&self) -> Vec<AudioEngineEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    /// Non-blocking decoder teardown for zero-stutter UI seeks/switches.
    /// The old decoder thread observes `stop_flag`, kills FFmpeg, and exits in <10ms
    /// while `generation` prevents any stale samples from entering the active ring buffer.
    fn stop_decoder_async(&mut self) {
        if let Some(flag) = self.decoder_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        let _ = self.decoder_thread.take();
    }

    fn stop_decoder_blocking(&mut self) {
        if let Some(flag) = self.decoder_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(h) = self.decoder_thread.take() {
            let _ = h.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_ffmpeg_pcm_args(
    source: &str,
    start_ms: i64,
    audio_stream_index: Option<usize>,
    speed: f32,
) -> Vec<String> {
    let is_http = source.starts_with("http://") || source.starts_with("https://");
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
    ];
    if is_http {
        args.extend([
            "-reconnect".into(),
            "1".into(),
            "-reconnect_streamed".into(),
            "1".into(),
            "-reconnect_delay_max".into(),
            "5".into(),
        ]);
    } else if start_ms > 50 {
        args.push("-ss".into());
        args.push(format!("{:.3}", start_ms as f64 / 1000.0));
    }
    args.push("-i".into());
    args.push(source.to_string());
    args.push("-vn".into());
    if let Some(idx) = audio_stream_index {
        args.push("-map".into());
        args.push(format!("0:{idx}"));
    } else {
        args.push("-map".into());
        args.push("0:a:0?".into());
    }
    if (speed - 1.0).abs() > 0.02 {
        args.push("-af".into());
        args.push(format!("atempo={:.2}", speed.clamp(0.5, 2.0)));
    }
    args.extend([
        "-f".into(),
        "f32le".into(),
        "-ac".into(),
        "2".into(),
        "-ar".into(),
        ENGINE_SAMPLE_RATE.to_string(),
        "pipe:1".into(),
    ]);
    args
}

#[allow(clippy::too_many_arguments)]
fn run_ffmpeg_audio_decoder(
    ffmpeg_bin: &str,
    source: &str,
    start_ms: i64,
    audio_stream_index: Option<usize>,
    speed: f32,
    generation: u64,
    queue: Arc<Mutex<PcmQueue>>,
    stop: Arc<AtomicBool>,
    event_tx: Sender<AudioEngineEvent>,
) {
    let args = build_ffmpeg_pcm_args(source, start_ms, audio_stream_index, speed);
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = event_tx.send(AudioEngineEvent::Error(format!(
                "FFmpeg audio decoder failed to start ({ffmpeg_bin}): {e}"
            )));
            return;
        }
    };

    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };
    let stderr_handle = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut captured = Vec::<u8>::new();
            let mut buf = [0u8; 512];
            while let Ok(n) = stderr.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if captured.len() < 4096 {
                    let take = (4096 - captured.len()).min(n);
                    captured.extend_from_slice(&buf[..take]);
                }
            }
            String::from_utf8_lossy(&captured).into_owned()
        })
    });

    let mut raw_buf = [0u8; 16_384]; // 2048 stereo f32 frames
    let mut leftover = Vec::<u8>::with_capacity(8);
    let mut total_samples_pushed = 0usize;

    while !stop.load(Ordering::Relaxed) {
        // Backpressure when PCM ring buffer has >= ~350ms queued
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let cur_len = queue.lock().map(|q| q.samples.len()).unwrap_or(0);
            if cur_len < RING_MAX_SAMPLES {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }

        match stdout.read(&mut raw_buf) {
            Ok(0) => break,
            Ok(n) => {
                let mut combined = Vec::with_capacity(leftover.len() + n);
                combined.extend_from_slice(&leftover);
                combined.extend_from_slice(&raw_buf[..n]);
                leftover.clear();

                let usable = (combined.len() / 8) * 8; // whole stereo f32 frames (8 bytes each)
                if usable < combined.len() {
                    leftover.extend_from_slice(&combined[usable..]);
                }

                if usable > 0
                    && let Ok(mut q) = queue.lock()
                    && q.generation == generation
                {
                    let (chunks, _) = combined[..usable].as_chunks::<4>();
                    for chunk in chunks {
                        let s = f32::from_le_bytes(*chunk);
                        q.samples.push_back(if s.is_finite() { s } else { 0.0 });
                    }
                    total_samples_pushed += usable / 4;
                }
            }
            Err(_) => break,
        }
    }

    if stop.load(Ordering::Relaxed) {
        let _ = child.kill();
        let _ = child.wait();
        if let Some(h) = stderr_handle {
            let _ = h.join();
        }
        return;
    }

    let status = child.wait();
    let err_msg = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let ok_exit = status.map(|s| s.success()).unwrap_or(false);

    if total_samples_pushed == 0 {
        let low_err = err_msg.to_ascii_lowercase();
        let missing_audio_stream = ok_exit
            || low_err.contains("does not contain any stream")
            || low_err.contains("matches no streams")
            || low_err.contains("output file is empty");
        if missing_audio_stream {
            // Valid media file with no audio stream (e.g. silent MP4/MKV) — let VideoEngine run on wall clock
            let _ = event_tx.send(AudioEngineEvent::NoAudioStream);
        } else {
            let clean = err_msg
                .lines()
                .next()
                .unwrap_or("Unsupported or unreadable audio stream");
            let _ = event_tx.send(AudioEngineEvent::Error(format!("Audio decode error: {clean}")));
        }
        return;
    }

    if let Ok(mut q) = queue.lock()
        && q.generation == generation
    {
        q.decoder_eof = true;
    }
}

#[cfg(target_os = "windows")]
mod win_wasapi_render {
    use super::{
        AudioControl, AudioEngineEvent, ENGINE_SAMPLE_RATE, PcmQueue, RealtimeEqBank,
    };
    use crate::visualizer::AudioTap;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    };
    use std::time::Duration;
    use windows::Win32::Media::Audio::{
        AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
        eConsole, eRender,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };

    const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

    pub fn run_render_loop(
        control: Arc<AudioControl>,
        queue: Arc<Mutex<PcmQueue>>,
        audio_tap: AudioTap,
        event_tx: Sender<AudioEngineEvent>,
        stop: Arc<AtomicBool>,
    ) {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();

            let mut eq = RealtimeEqBank::new(ENGINE_SAMPLE_RATE);
            let mut mix_buf = Vec::<f32>::with_capacity(4096);
            let mut tap_l = Vec::<f32>::with_capacity(2048);
            let mut tap_r = Vec::<f32>::with_capacity(2048);
            let mut last_reported_eof_gen = 0u64;
            let mut last_ab_trigger_ms = -1i64;

            while !stop.load(Ordering::Relaxed) {
                match render_session(
                    &control,
                    &queue,
                    &audio_tap,
                    &event_tx,
                    &stop,
                    &mut eq,
                    &mut mix_buf,
                    &mut tap_l,
                    &mut tap_r,
                    &mut last_reported_eof_gen,
                    &mut last_ab_trigger_ms,
                ) {
                    Ok(()) => break,
                    Err(e) => {
                        let wait_ms = if e.code() == AUDCLNT_E_DEVICE_INVALIDATED {
                            120
                        } else {
                            400
                        };
                        for _ in 0..(wait_ms / 40) {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(40));
                        }
                    }
                }
            }

            if should_uninit {
                CoUninitialize();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn render_session(
        control: &Arc<AudioControl>,
        queue: &Arc<Mutex<PcmQueue>>,
        audio_tap: &AudioTap,
        event_tx: &Sender<AudioEngineEvent>,
        stop: &Arc<AtomicBool>,
        eq: &mut RealtimeEqBank,
        mix_buf: &mut Vec<f32>,
        tap_l: &mut Vec<f32>,
        tap_r: &mut Vec<f32>,
        last_reported_eof_gen: &mut u64,
        last_ab_trigger_ms: &mut i64,
    ) -> windows::core::Result<()> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
        let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };

        let wf = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: 2,
            nSamplesPerSec: ENGINE_SAMPLE_RATE,
            nAvgBytesPerSec: ENGINE_SAMPLE_RATE * 2 * 4,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };

        // 80ms shared-mode WASAPI render buffer with automatic OS format/rate conversion
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        unsafe {
            audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                800_000,
                0,
                &wf as *const WAVEFORMATEX,
                None,
            )?;
        }

        let buffer_frames = unsafe { audio_client.GetBufferSize()? };
        let render_client: IAudioRenderClient = unsafe { audio_client.GetService()? };
        unsafe { audio_client.Start()? };
        let mut last_active_gen = 0u64;

        while !stop.load(Ordering::Relaxed) {
            let padding = unsafe { audio_client.GetCurrentPadding()? };
            let avail = buffer_frames.saturating_sub(padding);
            if avail < 128 {
                std::thread::sleep(Duration::from_millis(6));
                continue;
            }

            let frames = avail.min(960) as usize; // <= 20ms per chunk for low latency EQ
            let sample_count = frames * 2;
            mix_buf.clear();
            mix_buf.resize(sample_count, 0.0);

            let paused = control.paused.load(Ordering::Relaxed);
            let mut played_real_frames = 0usize;
            let mut reached_eof = false;
            let mut cur_gen = 0u64;

            if !paused && let Ok(mut q) = queue.lock() {
                cur_gen = q.generation;
                let pull = q.samples.len().min(sample_count);
                for slot in mix_buf.iter_mut().take(pull) {
                    if let Some(v) = q.samples.pop_front() {
                        *slot = v;
                    }
                }
                played_real_frames = pull / 2;
                if q.decoder_eof && q.samples.is_empty() && cur_gen != *last_reported_eof_gen {
                    reached_eof = true;
                }
            }

            if !paused && played_real_frames > 0 {
                if cur_gen != last_active_gen {
                    eq.reset_state();
                    last_active_gen = cur_gen;
                }
                let eq_on = control.eq_enabled.load(Ordering::Relaxed);
                let gains = control.read_eq_gains();
                let preamp = control.preamp_tenth_db.load(Ordering::Relaxed) as f32 / 10.0;
                let vol = control.volume_x1000.load(Ordering::Relaxed) as f32 / 1000.0;
                let muted = control.muted.load(Ordering::Relaxed);

                eq.process_block(
                    &mut mix_buf[..(played_real_frames * 2)],
                    tap_l,
                    tap_r,
                    eq_on,
                    &gains,
                    preamp,
                    vol,
                    muted,
                );
                audio_tap.push_internal_pcm(tap_l, tap_r, ENGINE_SAMPLE_RATE);

                control
                    .rendered_frames
                    .fetch_add(played_real_frames as u64, Ordering::Relaxed);

                if let Some(loop_a) = control.check_ab_loop_trigger() {
                    let now_pos = control.current_position_ms();
                    if (now_pos - *last_ab_trigger_ms).abs() > 300 {
                        *last_ab_trigger_ms = now_pos;
                        let _ = event_tx.send(AudioEngineEvent::AbLoopTriggered(loop_a));
                    }
                } else {
                    *last_ab_trigger_ms = -1;
                }
            }

            unsafe {
                let ptr = render_client.GetBuffer(frames as u32)?;
                let out_slice = std::slice::from_raw_parts_mut(ptr as *mut f32, sample_count);
                out_slice.copy_from_slice(mix_buf);
                render_client.ReleaseBuffer(frames as u32, 0)?;
            }

            if reached_eof && cur_gen > 0 {
                *last_reported_eof_gen = cur_gen;
                let _ = event_tx.send(AudioEngineEvent::TrackEnded);
            }
        }

        let _ = unsafe { audio_client.Stop() };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minplayer_core::media::ffmpeg::FfmpegToolkit;

    #[test]
    fn master_clock_and_ab_loop_trigger_accurately() {
        let ctrl = AudioControl::new();
        ctrl.base_position_ms.store(10_000, Ordering::Relaxed);
        ctrl.speed_x1000.store(1000, Ordering::Relaxed);
        ctrl.rendered_frames.store(48_000 * 5, Ordering::Relaxed); // +5s
        assert_eq!(ctrl.current_position_ms(), 15_000);

        ctrl.set_ab_loop(Some(12_000), Some(14_500));
        assert_eq!(ctrl.check_ab_loop_trigger(), Some(12_000));

        ctrl.set_ab_loop(Some(12_000), Some(18_000));
        assert_eq!(ctrl.check_ab_loop_trigger(), None);

        // 2x playback speed doubles elapsed media time per rendered frame
        ctrl.speed_x1000.store(2000, Ordering::Relaxed);
        assert_eq!(ctrl.current_position_ms(), 20_000);
        assert_eq!(ctrl.check_ab_loop_trigger(), Some(12_000));
    }

    #[test]
    fn ffmpeg_pcm_decoder_produces_stereo_f32_from_synthetic_wav() {
        let tk = FfmpegToolkit::detect(None);
        if !tk.available {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_pcm_decode_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let wav = tmp.join("tone.wav");

        let mut cmd = Command::new(&tk.ffmpeg_bin);
        cmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=0.4",
        ])
        .arg(&wav);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        assert!(cmd.status().unwrap().success());

        let q = Arc::new(Mutex::new(PcmQueue {
            samples: VecDeque::new(),
            decoder_eof: false,
            generation: 1,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, _rx) = mpsc::channel();

        let ff_bin = tk.ffmpeg_bin.clone();
        let wav_str = wav.to_string_lossy().into_owned();
        let q_bg = q.clone();
        let stop_bg = stop.clone();
        let decoder = std::thread::spawn(move || {
            run_ffmpeg_audio_decoder(&ff_bin, &wav_str, 0, None, 1.0, 1, q_bg, stop_bg, tx);
        });

        // Drain PCM ring buffer just like the WASAPI render consumer does
        let mut drained = Vec::<f32>::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let done = {
                let mut guard = q.lock().unwrap();
                drained.extend(guard.samples.drain(..));
                guard.decoder_eof
            };
            if done || std::time::Instant::now() > deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.store(true, Ordering::Relaxed);
        decoder.join().unwrap();

        assert!(q.lock().unwrap().decoder_eof);
        // 0.4s * 48000 Hz * 2 channels ~= 38,400 samples
        assert!(
            drained.len() > 30_000,
            "expected >30k decoded f32 samples, got {}",
            drained.len()
        );
        // FFmpeg lavfi sine defaults to -18 dBFS (0.125) -> mono-to-stereo pan (~0.0884 peak)
        let peak = drained.iter().copied().map(f32::abs).fold(0.0f32, f32::max);
        assert!(
            peak > 0.05 && peak < 0.25,
            "decoded sine peak out of expected range (~0.088): {peak}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn http_stream_args_include_reconnect_flags_and_skip_seek() {
        let args = build_ffmpeg_pcm_args("https://radio.example.com/live.m3u8", 30_000, None, 1.0);
        assert!(args.iter().any(|a| a == "-reconnect"));
        assert!(args.iter().any(|a| a == "-reconnect_streamed"));
        assert!(!args.iter().any(|a| a == "-ss"));
    }

    #[test]
    fn silent_video_emits_no_audio_stream_instead_of_eof() {
        let tk = FfmpegToolkit::detect(None);
        if !tk.available {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_silent_vid_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let mkv = tmp.join("silent.mkv");

        let mut cmd = Command::new(&tk.ffmpeg_bin);
        cmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=0x10b981:s=160x90:d=0.4:r=10",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&mkv);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        assert!(cmd.status().unwrap().success());

        let q = Arc::new(Mutex::new(PcmQueue {
            samples: VecDeque::new(),
            decoder_eof: false,
            generation: 1,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        run_ffmpeg_audio_decoder(
            &tk.ffmpeg_bin,
            &mkv.to_string_lossy(),
            0,
            None,
            1.0,
            1,
            q.clone(),
            stop,
            tx,
        );

        assert!(!q.lock().unwrap().decoder_eof);
        let ev = rx.try_recv().expect("expected NoAudioStream event");
        assert!(matches!(ev, AudioEngineEvent::NoAudioStream));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
