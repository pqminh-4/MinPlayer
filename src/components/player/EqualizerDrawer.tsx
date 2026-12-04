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
  const { eqOpen, setEqOpen, language } = useUIStore();
  const {
    eqPresetId,
    eqGains,
    bassBoost,
    stereoBalance,
    nightMode,
    crossfadeSeconds,
    applyEqPreset,
    setEqBand,
    setBassBoost,
    setStereoBalance,
    setNightMode,
    setCrossfadeSeconds,
  } = usePlayerStore();
  const t = getTranslations(language);

  // Build smooth SVG response curve preview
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
          initial={{ x: 460, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 460, opacity: 0 }}
          transition={{ type: 'spring', damping: 28, stiffness: 280 }}
          className="aurora-floating fixed top-14 right-3 bottom-24 z-45 flex w-[430px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-2xl"
        >
          {/* Header */}
          <div className="flex items-center justify-between border-b border-white/10 px-5 py-4">
            <div className="flex items-center gap-2.5">
              <div className="flex h-8 w-8 items-center justify-center rounded-xl bg-white/10 text-[rgb(var(--aurora-1))]">
                <Sliders size={16} />
              </div>
              <div>
                <h3 className="text-sm font-semibold text-white">{t.player.equalizer}</h3>
                <p className="text-[11px] text-slate-400">Web Audio DSP • 32Hz – 16kHz</p>
              </div>
            </div>
            <div className="flex items-center gap-1.5">
              <button
                onClick={() => applyEqPreset('flat')}
                className="aurora-pill flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs text-slate-200"
              >
                <RotateCcw size={12} />
                {t.player.resetEq}
              </button>
              <button
                onClick={() => setEqOpen(false)}
                className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white"
              >
                <X size={16} />
              </button>
            </div>
          </div>

          <div className="flex-1 space-y-5 overflow-y-auto p-5">
            {/* Presets */}
            <div className="flex flex-wrap gap-1.5">
              {EQ_PRESETS.map((p) => {
                const active = eqPresetId === p.id;
                return (
                  <button
                    key={p.id}
                    onClick={() => applyEqPreset(p.id)}
                    className={`rounded-xl px-2.5 py-1.5 text-xs font-medium transition ${
                      active
                        ? 'aurora-active-nav text-white'
                        : 'bg-white/[0.05] text-slate-300 hover:bg-white/10 hover:text-white'
                    }`}
                  >
                    {p.name}
                  </button>
                );
              })}
            </div>

            {/* Luminous Curve Preview */}
            <div className="rounded-xl border border-white/10 bg-slate-950/55 p-2">
              <svg viewBox="0 0 400 104" className="h-24 w-full">
                <defs>
                  <linearGradient id="eqLine" x1="0%" y1="0%" x2="100%" y2="0%">
                    <stop offset="0%" stopColor="rgb(var(--aurora-1))" />
                    <stop offset="50%" stopColor="rgb(var(--aurora-2))" />
                    <stop offset="100%" stopColor="rgb(var(--aurora-3))" />
                  </linearGradient>
                </defs>
                <line x1="16" y1="52" x2="384" y2="52" stroke="rgba(255,255,255,0.12)" strokeDasharray="4 4" />
                <polyline
                  fill="none"
                  stroke="url(#eqLine)"
                  strokeWidth="2.8"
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
                      r="3.8"
                      fill="#ffffff"
                      stroke="rgb(var(--aurora-1))"
                      strokeWidth="1.5"
                    />
                  );
                })}
              </svg>
            </div>

            {/* 10 Vertical Band Sliders */}
            <div className="grid grid-cols-10 gap-1 rounded-xl border border-white/10 bg-white/[0.03] px-2 py-3">
              {EQ_FREQUENCIES.map((freq, idx) => (
                <div key={freq} className="flex flex-col items-center gap-1.5">
                  <span className="font-mono-num text-[10px] text-cyan-200/90">
                    {eqGains[idx] > 0 ? `+${eqGains[idx].toFixed(0)}` : eqGains[idx].toFixed(0)}
                  </span>
                  <input
                    type="range"
                    min={-12}
                    max={12}
                    step={0.5}
                    value={eqGains[idx]}
                    onChange={(e) => setEqBand(idx, parseFloat(e.target.value))}
                    className="aurora-eq-slider"
                  />
                  <span className="font-mono-num text-[10px] text-slate-400">
                    {formatFreq(freq)}
                  </span>
                </div>
              ))}
            </div>

            {/* Extra DSP Sliders */}
            <div className="space-y-4 rounded-xl border border-white/10 bg-white/[0.03] p-4">
              <div>
                <div className="mb-1.5 flex items-center justify-between text-xs">
                  <span className="flex items-center gap-1.5 font-medium text-slate-200">
                    <Waves size={14} className="text-[rgb(var(--aurora-1))]" />
                    {t.player.bassBoost}
                  </span>
                  <span className="font-mono-num text-cyan-200">+{bassBoost.toFixed(1)} dB</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={12}
                  step={0.5}
                  value={bassBoost}
                  onChange={(e) => setBassBoost(parseFloat(e.target.value))}
                  className="aurora-slider w-full"
                />
              </div>

              <div>
                <div className="mb-1.5 flex items-center justify-between text-xs">
                  <span className="font-medium text-slate-200">{t.player.balance}</span>
                  <span className="font-mono-num text-slate-300">
                    {stereoBalance === 0
                      ? 'Center'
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
                  className="aurora-slider w-full"
                />
              </div>

              <div>
                <div className="mb-1.5 flex items-center justify-between text-xs">
                  <span className="font-medium text-slate-200">{t.player.crossfade}</span>
                  <span className="font-mono-num text-cyan-200">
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
                  className="aurora-slider w-full"
                />
              </div>

              <label className="flex cursor-pointer items-center justify-between rounded-xl border border-white/10 bg-white/[0.04] px-3.5 py-2.5">
                <span className="flex items-center gap-2 text-xs font-medium text-slate-200">
                  <Moon size={14} className="text-indigo-300" />
                  {t.player.nightMode}
                </span>
                <input
                  type="checkbox"
                  checked={nightMode}
                  onChange={(e) => setNightMode(e.target.checked)}
                  className="h-4 w-4 accent-cyan-400"
                />
              </label>
            </div>
          </div>
        </motion.aside>
      )}
    </AnimatePresence>
  );
}
