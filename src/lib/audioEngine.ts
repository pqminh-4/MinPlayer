import type { EqualizerPreset } from '@/types/media';

export const EQ_FREQUENCIES = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

export const EQ_PRESETS: EqualizerPreset[] = [
  { id: 'flat', name: 'Flat (Studio)', gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], bassBoost: 0 },
  { id: 'aurora', name: 'Aurora Hi-Fi', gains: [2.5, 3, 1.5, 0, -0.5, 1, 2.5, 3.5, 4, 3], bassBoost: 2 },
  { id: 'deep_bass', name: 'Deep Bass', gains: [6.5, 5.5, 4, 2, 0, 0, 0.5, 1, 1.5, 1], bassBoost: 5 },
  { id: 'vocal', name: 'Vocal Clarity', gains: [-2, -1.5, 0, 2, 4, 4.5, 3.5, 2, 1, 0], bassBoost: 0 },
  { id: 'electronic', name: 'Electronic / EDM', gains: [5, 4.5, 2, 0, -1.5, 1, 2.5, 4, 5, 4.5], bassBoost: 4 },
  { id: 'cinema', name: 'Cinema Surround', gains: [4, 3, 1.5, 0.5, 2.5, 3.5, 2, 1.5, 2.5, 2], bassBoost: 3 },
  { id: 'acoustic', name: 'Acoustic Warmth', gains: [2, 2.5, 2, 1, 1.5, 2, 3, 2.5, 2, 1.5], bassBoost: 1 },
  { id: 'rock', name: 'Rock Arena', gains: [4, 3, 1, -1, -1.5, 1.5, 3.5, 4.5, 4, 3], bassBoost: 2 },
  { id: 'classical', name: 'Classical Hall', gains: [1, 1.5, 1, 0, 0, 0.5, 1.5, 2.5, 3.5, 4], bassBoost: 0 },
];

type TimeCallback = (currentTime: number, duration: number) => void;
type VoidCallback = () => void;

/**
 * Dual-Deck Web Audio Engine supporting:
 * - Seamless crossfade between Deck A and Deck B
 * - Shared 10-band Peaking Equalizer + Bass Boost + Stereo Pan + Night Mode Compressor
 * - Volume Boost up to 200% (gain 0.0 .. 2.0)
 * - Video element routing so Cinema Pro inherits full EQ, 200% Boost & Visualizer
 * - Real-time FFT AnalyserNode driving Visualizers and Audio-Reactive Aurora Backdrop
 */
class AuroraAudioEngine {
  private ctx: AudioContext | null = null;
  private decks: [HTMLAudioElement, HTMLAudioElement];
  private deckSources: [MediaElementAudioSourceNode | null, MediaElementAudioSourceNode | null] = [null, null];
  private deckGains: [GainNode | null, GainNode | null] = [null, null];
  private activeDeck: 0 | 1 = 0;

  private attachedVideo: HTMLVideoElement | null = null;
  private videoSourceMap = new WeakMap<HTMLVideoElement, MediaElementAudioSourceNode>();
  private videoSource: MediaElementAudioSourceNode | null = null;
  private videoDelayNode: DelayNode | null = null;
  private videoGain: GainNode | null = null;
  private videoAudioDelayMs = 0;

  private preampGain: GainNode | null = null;
  private eqFilters: BiquadFilterNode[] = [];
  private bassFilter: BiquadFilterNode | null = null;
  private panner: StereoPannerNode | null = null;
  private compressor: DynamicsCompressorNode | null = null;
  private masterGain: GainNode | null = null;
  private analyser: AnalyserNode | null = null;

  private freqBuffer: Uint8Array<ArrayBuffer> = new Uint8Array(new ArrayBuffer(1024));
  private timeBuffer: Uint8Array<ArrayBuffer> = new Uint8Array(new ArrayBuffer(2048));

  private eqGains: number[] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  private bassBoostDb = 0;
  private stereoPan = 0;
  private volume = 0.85; // 0.0 .. 2.0 (200%)
  private muted = false;
  private nightMode = false;
  private playbackRate = 1.0;

  private onTimeUpdateCb: TimeCallback | null = null;
  private onEndedCb: VoidCallback | null = null;
  private onCrossfadeTriggerCb: VoidCallback | null = null;
  private shouldTriggerCrossfadeCb: (() => boolean) | null = null;
  private crossfadeSeconds = 0;
  private crossfadeTriggeredForDeck = false;
  private crossfadeTimerId: number | null = null;
  private playSeq = 0;
  private activeTranscodeOffsetSec = 0;
  private activeKnownDurationSec = 0;

  constructor() {
    const a = new Audio();
    const b = new Audio();
    for (const el of [a, b]) {
      el.crossOrigin = 'anonymous';
      el.preload = 'auto';
    }
    this.decks = [a, b];
    this.bindDeckEvents(0);
    this.bindDeckEvents(1);
  }

  private bindDeckEvents(index: 0 | 1) {
    const el = this.decks[index];
    el.addEventListener('timeupdate', () => {
      if (index !== this.activeDeck) return;
      const cur = this.activeTranscodeOffsetSec + (el.currentTime || 0);
      const dur =
        this.activeKnownDurationSec > 0
          ? this.activeKnownDurationSec
          : Number.isFinite(el.duration)
            ? el.duration
            : 0;
      this.onTimeUpdateCb?.(cur, dur);

      if (
        this.crossfadeSeconds > 0.5 &&
        dur > this.crossfadeSeconds + 3 &&
        dur - cur <= this.crossfadeSeconds &&
        !this.crossfadeTriggeredForDeck
      ) {
        const allowCrossfade = this.shouldTriggerCrossfadeCb
          ? this.shouldTriggerCrossfadeCb()
          : true;
        if (allowCrossfade) {
          this.crossfadeTriggeredForDeck = true;
          this.onCrossfadeTriggerCb?.();
        }
      }
    });

    el.addEventListener('ended', () => {
      if (index !== this.activeDeck) return;
      if (!this.crossfadeTriggeredForDeck) {
        this.onEndedCb?.();
      }
    });
  }

  public ensureGraph() {
    if (this.ctx) {
      if (this.ctx.state === 'suspended') {
        void this.ctx.resume();
      }
      return;
    }

    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    const ctx = new AudioCtx();
    this.ctx = ctx;

    this.preampGain = ctx.createGain();
    this.preampGain.gain.value = 1.0;

    // 10-band Peaking Equalizer
    this.eqFilters = EQ_FREQUENCIES.map((freq, idx) => {
      const f = ctx.createBiquadFilter();
      f.type = 'peaking';
      f.frequency.value = freq;
      f.Q.value = 1.4;
      f.gain.value = this.eqGains[idx] ?? 0;
      return f;
    });

    // Low-Shelf Bass Boost
    this.bassFilter = ctx.createBiquadFilter();
    this.bassFilter.type = 'lowshelf';
    this.bassFilter.frequency.value = 85;
    this.bassFilter.gain.value = this.bassBoostDb;

    // Stereo Balance
    this.panner = ctx.createStereoPanner();
    this.panner.pan.value = this.stereoPan;

    // Night Mode Dynamics Compressor
    this.compressor = ctx.createDynamicsCompressor();
    this.applyNightModeParams();

    // Master Volume (supports 0..200% boost)
    this.masterGain = ctx.createGain();
    this.masterGain.gain.value = this.muted ? 0 : this.volume;

    // Analyser for Visualizer & Audio-Reactive Aurora (pre-fader so amplitude stays balanced at any volume)
    this.analyser = ctx.createAnalyser();
    this.analyser.fftSize = 2048;
    this.analyser.minDecibels = -86;
    this.analyser.maxDecibels = -18;
    this.analyser.smoothingTimeConstant = 0.68;
    this.freqBuffer = new Uint8Array(new ArrayBuffer(this.analyser.frequencyBinCount));
    this.timeBuffer = new Uint8Array(new ArrayBuffer(this.analyser.fftSize));

    // Chain: Preamp -> EQ[0..9] -> Bass -> Pan -> Compressor -> Analyser (Pre-Fader) -> Master -> Out
    let prev: AudioNode = this.preampGain;
    for (const eq of this.eqFilters) {
      prev.connect(eq);
      prev = eq;
    }
    prev.connect(this.bassFilter);
    this.bassFilter.connect(this.panner);
    this.panner.connect(this.compressor);
    this.compressor.connect(this.analyser);
    this.analyser.connect(this.masterGain);
    this.masterGain.connect(ctx.destination);

    // Connect Audio Decks A & B — ALWAYS reset deck.volume to 1.0 so masterGain is the single volume stage!
    for (const idx of [0, 1] as const) {
      this.decks[idx].volume = 1.0;
      this.decks[idx].muted = false;
      const src = ctx.createMediaElementSource(this.decks[idx]);
      const gain = ctx.createGain();
      gain.gain.value = idx === this.activeDeck ? 1 : 0;
      src.connect(gain);
      gain.connect(this.preampGain);
      this.deckSources[idx] = src;
      this.deckGains[idx] = gain;
    }
  }

  public isVideoAttached(videoEl: HTMLVideoElement | null): boolean {
    return Boolean(videoEl && this.attachedVideo === videoEl);
  }

  public detachVideoTracking() {
    try {
      this.videoSource?.disconnect();
      this.videoDelayNode?.disconnect();
      this.videoGain?.disconnect();
    } catch {
      // Ignore already-disconnected nodes
    }
    this.attachedVideo = null;
    this.videoSource = null;
    this.videoDelayNode = null;
    this.videoGain = null;
  }

  public attachVideoElement(videoEl: HTMLVideoElement) {
    this.ensureGraph();
    if (!this.ctx || !this.preampGain) return;
    if (this.attachedVideo === videoEl) return;

    // Cleanly disconnect any previous video chain first
    this.detachVideoTracking();

    this.attachedVideo = videoEl;
    try {
      let src = this.videoSourceMap.get(videoEl);
      if (!src) {
        src = this.ctx.createMediaElementSource(videoEl);
        this.videoSourceMap.set(videoEl, src);
      }
      this.videoSource = src;
      this.videoDelayNode = this.ctx.createDelay(3.0);
      this.videoDelayNode.delayTime.value = Math.max(0, Math.min(3.0, this.videoAudioDelayMs / 1000));
      this.videoGain = this.ctx.createGain();
      this.videoGain.gain.value = 1.0;
      this.videoSource.connect(this.videoDelayNode);
      this.videoDelayNode.connect(this.videoGain);
      this.videoGain.connect(this.preampGain);
    } catch {
      this.attachedVideo = null;
    }
  }

  public setVideoAudioDelay(delayMs: number) {
    this.videoAudioDelayMs = Math.max(0, Math.min(3000, delayMs));
    if (this.videoDelayNode && this.ctx) {
      this.videoDelayNode.delayTime.setTargetAtTime(
        this.videoAudioDelayMs / 1000,
        this.ctx.currentTime,
        0.02,
      );
    }
  }

  public setCallbacks(opts: {
    onTimeUpdate?: TimeCallback;
    onEnded?: VoidCallback;
    onCrossfadeTrigger?: VoidCallback;
    shouldTriggerCrossfade?: () => boolean;
  }) {
    if (opts.onTimeUpdate) this.onTimeUpdateCb = opts.onTimeUpdate;
    if (opts.onEnded) this.onEndedCb = opts.onEnded;
    if (opts.onCrossfadeTrigger) this.onCrossfadeTriggerCb = opts.onCrossfadeTrigger;
    if (opts.shouldTriggerCrossfade) this.shouldTriggerCrossfadeCb = opts.shouldTriggerCrossfade;
  }

  public setCrossfadeSeconds(seconds: number) {
    this.crossfadeSeconds = Math.max(0, Math.min(12, seconds));
  }

  public getPlaySeq(): number {
    return this.playSeq;
  }

  public async playAudioUrl(
    url: string,
    startSec = 0,
    useCrossfade = false,
    opts?: { isTranscoded?: boolean; knownDurationSec?: number },
  ): Promise<{ stale: boolean }> {
    this.ensureGraph();
    const mySeq = ++this.playSeq;

    if (this.crossfadeTimerId !== null) {
      window.clearTimeout(this.crossfadeTimerId);
      this.crossfadeTimerId = null;
    }

    const fadeSec = useCrossfade ? this.crossfadeSeconds : 0;
    const prevIdx = this.activeDeck;
    const nextIdx: 0 | 1 = fadeSec > 0.5 ? (prevIdx === 0 ? 1 : 0) : prevIdx;
    const otherIdx: 0 | 1 = nextIdx === 0 ? 1 : 0;

    const prevDeck = this.decks[prevIdx];
    const nextDeck = this.decks[nextIdx];
    this.activeDeck = nextIdx;
    this.crossfadeTriggeredForDeck = false;
    this.activeTranscodeOffsetSec = opts?.isTranscoded ? Math.max(0, startSec) : 0;
    this.activeKnownDurationSec = opts?.knownDurationSec ?? 0;

    const seekOnLoad = !opts?.isTranscoded && startSec > 0.1 ? startSec : 0;
    nextDeck.src = url;
    nextDeck.playbackRate = this.playbackRate;

    if (seekOnLoad > 0) {
      const applySeek = () => {
        if (this.playSeq !== mySeq) return;
        try {
          if (Number.isFinite(nextDeck.duration) && nextDeck.duration > 0) {
            nextDeck.currentTime = Math.min(nextDeck.duration - 0.5, seekOnLoad);
          } else {
            nextDeck.currentTime = seekOnLoad;
          }
        } catch {
          // Ignore seek errors on streams
        }
      };
      if (nextDeck.readyState >= 1) {
        applySeek();
      } else {
        nextDeck.addEventListener('loadedmetadata', applySeek, { once: true });
      }
    }

    if (this.ctx && this.deckGains[nextIdx] && this.deckGains[otherIdx]) {
      const now = this.ctx.currentTime;
      if (fadeSec > 0.5 && prevIdx !== nextIdx) {
        this.deckGains[nextIdx]!.gain.cancelScheduledValues(now);
        this.deckGains[nextIdx]!.gain.setValueAtTime(0.001, now);
        this.deckGains[nextIdx]!.gain.linearRampToValueAtTime(1.0, now + fadeSec);

        this.deckGains[prevIdx]!.gain.cancelScheduledValues(now);
        this.deckGains[prevIdx]!.gain.setValueAtTime(
          Math.max(0.001, this.deckGains[prevIdx]!.gain.value),
          now,
        );
        this.deckGains[prevIdx]!.gain.linearRampToValueAtTime(0.0, now + fadeSec);

        this.crossfadeTimerId = window.setTimeout(() => {
          this.crossfadeTimerId = null;
          if (this.activeDeck !== prevIdx) {
            prevDeck.pause();
            prevDeck.currentTime = 0;
          }
        }, fadeSec * 1000 + 120);
      } else {
        // Immediate switch: ALWAYS pause the inactive deck (even if a crossfade was in flight!)
        this.decks[otherIdx].pause();
        try {
          this.decks[otherIdx].currentTime = 0;
        } catch {
          // Ignore if no source loaded
        }
        this.deckGains[nextIdx]!.gain.cancelScheduledValues(now);
        this.deckGains[nextIdx]!.gain.setValueAtTime(1.0, now);
        this.deckGains[otherIdx]!.gain.cancelScheduledValues(now);
        this.deckGains[otherIdx]!.gain.setValueAtTime(0.0, now);
      }
    }

    // Restore master gain cleanly in case sleep timer faded it out earlier
    this.applyMasterVolume();
    try {
      await nextDeck.play();
      return { stale: this.playSeq !== mySeq };
    } catch (err) {
      if (this.playSeq !== mySeq || (err instanceof DOMException && err.name === 'AbortError')) {
        return { stale: true };
      }
      throw err;
    }
  }

  public pauseAudio() {
    this.decks[0].pause();
    this.decks[1].pause();
  }

  public hasActiveSource(): boolean {
    return Boolean(this.decks[this.activeDeck].src);
  }

  public async resumeAudio() {
    this.ensureGraph();
    this.applyMasterVolume();
    const deck = this.decks[this.activeDeck];
    if (deck.src) {
      await deck.play();
    }
  }

  public seekAudio(seconds: number) {
    const deck = this.decks[this.activeDeck];
    if (Number.isFinite(seconds) && seconds >= 0) {
      deck.currentTime = seconds;
    }
  }

  public stopAudio() {
    this.playSeq++;
    if (this.crossfadeTimerId !== null) {
      window.clearTimeout(this.crossfadeTimerId);
      this.crossfadeTimerId = null;
    }
    this.activeTranscodeOffsetSec = 0;
    this.activeKnownDurationSec = 0;
    for (const d of this.decks) {
      d.pause();
      d.removeAttribute('src');
      d.load();
    }
  }

  public setPlaybackRate(rate: number) {
    this.playbackRate = rate;
    this.decks[0].playbackRate = rate;
    this.decks[1].playbackRate = rate;
  }

  public setVolume(vol: number) {
    this.volume = Math.max(0, Math.min(2.0, vol));
    this.applyMasterVolume();
  }

  public setMuted(muted: boolean) {
    this.muted = muted;
    this.applyMasterVolume();
  }

  private applyMasterVolume() {
    const target = this.muted ? 0 : this.volume;
    if (this.ctx && this.masterGain) {
      const now = this.ctx.currentTime;
      // Cancel any active sleep-timer linear ramp before smoothly targeting the new volume
      this.masterGain.gain.cancelScheduledValues(now);
      this.masterGain.gain.setTargetAtTime(target, now, 0.02);
    } else {
      const clamped = Math.min(1, target);
      this.decks[0].volume = clamped;
      this.decks[1].volume = clamped;
    }
  }

  public fadeOutForSleep(durationSeconds: number) {
    if (!this.ctx || !this.masterGain) return;
    const now = this.ctx.currentTime;
    this.masterGain.gain.cancelScheduledValues(now);
    this.masterGain.gain.setValueAtTime(this.masterGain.gain.value, now);
    this.masterGain.gain.linearRampToValueAtTime(0.0, now + Math.max(1, durationSeconds));
  }

  public setEqBand(bandIndex: number, gainDb: number) {
    const clamped = Math.max(-12, Math.min(12, gainDb));
    this.eqGains[bandIndex] = clamped;
    if (this.eqFilters[bandIndex] && this.ctx) {
      this.eqFilters[bandIndex].gain.setTargetAtTime(clamped, this.ctx.currentTime, 0.02);
    }
  }

  public setAllEqBands(gains: number[]) {
    gains.slice(0, 10).forEach((g, idx) => this.setEqBand(idx, g));
  }

  public setBassBoost(db: number) {
    this.bassBoostDb = Math.max(0, Math.min(12, db));
    if (this.bassFilter && this.ctx) {
      this.bassFilter.gain.setTargetAtTime(this.bassBoostDb, this.ctx.currentTime, 0.03);
    }
  }

  public setBalance(pan: number) {
    this.stereoPan = Math.max(-1, Math.min(1, pan));
    if (this.panner && this.ctx) {
      this.panner.pan.setTargetAtTime(this.stereoPan, this.ctx.currentTime, 0.02);
    }
  }

  public setNightMode(enabled: boolean) {
    this.nightMode = enabled;
    this.applyNightModeParams();
  }

  private applyNightModeParams() {
    if (!this.compressor || !this.ctx) return;
    const now = this.ctx.currentTime;
    if (this.nightMode) {
      this.compressor.threshold.setValueAtTime(-28, now);
      this.compressor.knee.setValueAtTime(24, now);
      this.compressor.ratio.setValueAtTime(6, now);
      this.compressor.attack.setValueAtTime(0.005, now);
      this.compressor.release.setValueAtTime(0.22, now);
    } else {
      this.compressor.threshold.setValueAtTime(0, now);
      this.compressor.ratio.setValueAtTime(1, now);
    }
  }

  public getFrequencyData(): Uint8Array {
    if (this.analyser) {
      this.analyser.getByteFrequencyData(this.freqBuffer);
    } else {
      this.freqBuffer.fill(0);
    }
    return this.freqBuffer;
  }

  public getTimeDomainData(): Uint8Array {
    if (this.analyser) {
      this.analyser.getByteTimeDomainData(this.timeBuffer);
    } else {
      this.timeBuffer.fill(128);
    }
    return this.timeBuffer;
  }

  public getSampleRate(): number {
    return this.ctx?.sampleRate ?? 48000;
  }

  public getBassEnergy(): number {
    if (!this.analyser) return 0;
    this.analyser.getByteFrequencyData(this.freqBuffer);
    let sum = 0;
    for (let i = 1; i <= 14; i++) {
      sum += this.freqBuffer[i];
    }
    return Math.min(1, sum / (14 * 210));
  }
}

export const audioEngine = new AuroraAudioEngine();
