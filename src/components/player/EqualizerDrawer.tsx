import { AnimatePresence, motion } from 'framer-motion';
import { Moon, RotateCcw, Sliders, Waves, X } from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { EQ_FREQUENCIES, EQ_PRESETS } from '@/lib/audioEngine';
import { getTranslations } from '@/i18n/translations';

function formatFreq(hz: number): string {
  return hz >= 1000 ? `${hz / 1000}k` : `${hz}`;
}

export function EqualizerDrawer() {
  const { eqOpen, setEqOpen, cinemaOpen, language } = useUIStore();
  const {
    eqPresetId,
    eqGains,
    bassBoost,
    stereoBalance,
    nightMode,
    crossfadeSeconds,
    cinemaDspEnabled,
    setCinemaDspEnabled,
    applyEqPreset,
    setEqBand,
    setBassBoost,
    setStereoBalance,
    setNightMode,
    setCrossfadeSeconds,
  } = usePlayerStore();
  const t = getTranslations(language);

  const curvePoints = eqGains
    .map((db, idx) => {
      const x = (idx / 9) * 360 + 20;
      const y = 52 - (db / 12) * 38;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(' ');

  return (
    <AnimatePresence>
      {eqOpen && (
        <motion.aside
          initial={{ x: 440, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 440, opacity: 0 }}
          transition={{ duration: 0.2, ease: [0.2, 0, 0, 1] }}
          className="studio-floating fixed top-14 right-3.5 bottom-22 z-45 flex w-[420px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-xl"
        >
          {/* Header */}
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-3.5">
            <div className="flex items-center gap-2.5">
              <div className="flex h-7 w-7 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--accent)]">
                <Sliders size={14} />
              </div>
              <div>
                <h3 className="text-[13px] font-semibold text-[var(--text-primary)]">
                  {t.player.equalizer}
                </h3>
                <p className="text-[11px] text-[var(--text-muted)]">Web Audio DSP · 32Hz – 16kHz</p>
              </div>
            </div>
            <div className="flex items-center gap-1">
              <button
                onClick={() => applyEqPreset('flat')}
                className="studio-btn-secondary flex h-7 items-center gap-1 rounded-md px-2 text-[11px]"
              >
                <RotateCcw size={11} />
                {t.player.resetEq}
              </button>
              <button
                onClick={() => setEqOpen(false)}
                className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
              >
                <X size={15} />
              </button>
            </div>
          </div>

          <div className="flex-1 space-y-4 overflow-y-auto p-4">
            {cinemaOpen && cinemaDspEnabled && (
              <div className="flex items-center justify-between gap-2 rounded-xl border border-[var(--accent-border)] bg-[var(--accent-soft)] px-3 py-2 text-[11px]">
                <span className="font-medium text-[var(--text-primary)]">
                  {t.player.cinemaDspActive}
                </span>
                <button
                  type="button"
                  onClick={() => setCinemaDspEnabled(false)}
                  className="studio-btn-secondary shrink-0 rounded-md px-2 py-1 text-[10.5px]"
                >
                  {t.player.cinemaDspReset}
                </button>
              </div>
            )}

            {/* Presets */}
            <div className="flex flex-wrap gap-1.5">
              {EQ_PRESETS.map((p) => {
                const active = eqPresetId === p.id;
                return (
                  <button
                    key={p.id}
                    onClick={() => applyEqPreset(p.id)}
                    className={`rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                      active
                        ? 'studio-active-pill'
                        : 'border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    {p.name}
                  </button>
                );
              })}
            </div>

            {/* Clean Response Curve */}
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2">
              <svg viewBox="0 0 400 104" className="h-24 w-full">
                <line
                  x1="16"
                  y1="52"
                  x2="384"
                  y2="52"
                  stroke="currentColor"
                  className="text-[var(--border-strong)]"
                  strokeDasharray="3 4"
                />
                <polyline
                  fill="none"
                  stroke="var(--accent-solid)"
                  strokeWidth="2.2"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  points={curvePoints}
                />
                {eqGains.map((db, idx) => {
                  const cx = (idx / 9) * 360 + 20;
                  const cy = 52 - (db / 12) * 38;
                  return (
                    <circle
                      key={idx}
                      cx={cx}
                      cy={cy}
                      r="3.4"
                      fill="var(--bg-surface)"
                      stroke="var(--accent-solid)"
                      strokeWidth="1.8"
                    />
                  );
                })}
              </svg>
            </div>

            {/* 10 Vertical Band Sliders */}
            <div className="grid grid-cols-10 gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-3">
              {EQ_FREQUENCIES.map((freq, idx) => (
                <div key={freq} className="flex flex-col items-center gap-1.5">
                  <span className="font-mono-num text-[10px] text-[var(--text-secondary)]">
                    {eqGains[idx] > 0 ? `+${eqGains[idx].toFixed(0)}` : eqGains[idx].toFixed(0)}
                  </span>
                  <input
                    type="range"
                    min={-12}
                    max={12}
                    step={0.5}
                    value={eqGains[idx]}
                    onChange={(e) => setEqBand(idx, parseFloat(e.target.value))}
                    className="studio-eq-slider"
                  />
                  <span className="font-mono-num text-[10px] text-[var(--text-muted)]">
                    {formatFreq(freq)}
                  </span>
                </div>
              ))}
            </div>

            {/* Extra DSP Sliders */}
            <div className="space-y-3.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3.5">
              <div>
                <div className="mb-1.5 flex items-center justify-between text-xs">
                  <span className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                    <Waves size={13} className="text-[var(--accent)]" />
                    {t.player.bassBoost}
                  </span>
                  <span className="font-mono-num text-[var(--accent)]">+{bassBoost.toFixed(1)} dB</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={12}
                  step={0.5}
                  value={bassBoost}
                  onChange={(e) => setBassBoost(parseFloat(e.target.value))}
                  className="studio-slider w-full"
                />
              </div>

              <div>
                <div className="mb-1.5 flex items-center justify-between text-xs">
                  <span className="font-medium text-[var(--text-primary)]">{t.player.balance}</span>
                  <span className="font-mono-num text-[var(--text-secondary)]">
                    {stereoBalance === 0
                      ? t.player.balanceCenter
                      : stereoBalance < 0
                        ? `L ${Math.round(Math.abs(stereoBalance) * 100)}%`
                        : `R ${Math.round(stereoBalance * 100)}%`}
                  </span>
                </div>
                <input
                  type="range"
                  min={-1}
                  max={1}
                  step={0.05}
                  value={stereoBalance}
                  onChange={(e) => setStereoBalance(parseFloat(e.target.value))}
                  className="studio-slider w-full"
                />
              </div>

              <div>
                <div className="mb-1.5 flex items-center justify-between text-xs">
                  <span className="font-medium text-[var(--text-primary)]">{t.player.crossfade}</span>
                  <span className="font-mono-num text-[var(--accent)]">
                    {crossfadeSeconds === 0 ? t.common.off : `${crossfadeSeconds}s`}
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={12}
                  step={1}
                  value={crossfadeSeconds}
                  onChange={(e) => setCrossfadeSeconds(parseInt(e.target.value, 10))}
                  className="studio-slider w-full"
                />
              </div>

              <label className="flex cursor-pointer items-center justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
                <span className="flex items-center gap-2 text-xs font-medium text-[var(--text-primary)]">
                  <Moon size={13} className="text-[var(--text-muted)]" />
                  {t.player.nightMode}
                </span>
                <input
                  type="checkbox"
                  checked={nightMode}
                  onChange={(e) => setNightMode(e.target.checked)}
                  className="h-4 w-4 accent-[var(--accent-solid)]"
                />
              </label>
            </div>
          </div>
        </motion.aside>
      )}
    </AnimatePresence>
  );
}
