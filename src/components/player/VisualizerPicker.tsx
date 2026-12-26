import { useEffect, useRef, type RefObject } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { AudioWaveform, Power, RotateCcw } from 'lucide-react';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import {
  VISUALIZER_PALETTES,
  VISUALIZER_STYLES,
  type ActiveVisualizerMode,
} from '@/lib/visualizer/presets';
import { getTranslations } from '@/i18n/translations';
import type { VisualizerMode } from '@/types/media';

interface VisualizerModeIconProps {
  mode: VisualizerMode;
  className?: string;
}

export function VisualizerModeIcon({ mode, className = 'h-6 w-9' }: VisualizerModeIconProps) {
  switch (mode) {
    case 'prism_bars':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <rect x="2" y="10" width="3.2" height="7" rx="1.5" fill="currentColor" opacity="0.7" />
          <rect x="7" y="6" width="3.2" height="11" rx="1.5" fill="currentColor" opacity="0.88" />
          <rect x="12" y="3" width="3.2" height="14" rx="1.5" fill="currentColor" />
          <rect x="17" y="7" width="3.2" height="10" rx="1.5" fill="currentColor" opacity="0.92" />
          <rect x="22" y="4.5" width="3.2" height="12.5" rx="1.5" fill="currentColor" />
          <rect x="27" y="9" width="3.2" height="8" rx="1.5" fill="currentColor" opacity="0.8" />
          <rect x="32" y="12" width="2.8" height="5" rx="1.4" fill="currentColor" opacity="0.6" />
          <line x1="1" y1="18.2" x2="35" y2="18.2" stroke="currentColor" strokeOpacity="0.35" strokeWidth="1" />
        </svg>
      );
    case 'mirror_pulse':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <line x1="1" y1="11" x2="35" y2="11" stroke="currentColor" strokeOpacity="0.3" strokeWidth="1" />
          <rect x="4" y="9" width="2.4" height="4" rx="1.2" fill="currentColor" opacity="0.55" />
          <rect x="8.5" y="7" width="2.4" height="8" rx="1.2" fill="currentColor" opacity="0.75" />
          <rect x="13" y="4" width="2.6" height="14" rx="1.3" fill="currentColor" opacity="0.95" />
          <rect x="17" y="2" width="2.8" height="18" rx="1.4" fill="currentColor" />
          <rect x="21.2" y="4" width="2.6" height="14" rx="1.3" fill="currentColor" opacity="0.95" />
          <rect x="25.8" y="7" width="2.4" height="8" rx="1.2" fill="currentColor" opacity="0.75" />
          <rect x="30.2" y="9" width="2.4" height="4" rx="1.2" fill="currentColor" opacity="0.55" />
        </svg>
      );
    case 'aurora_silk':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <path d="M1 15C6 6 11 17 17 9C23 2 28 14 35 8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          <path d="M1 17C8 11 13 6 20 13C26 19 30 11 35 13" stroke="currentColor" strokeOpacity="0.55" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      );
    case 'solar_halo':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <circle cx="18" cy="11" r="4.5" stroke="currentColor" strokeOpacity="0.65" strokeWidth="1.4" />
          <circle cx="18" cy="11" r="1.4" fill="currentColor" opacity="0.7" />
          <path
            d="M18 2V4.8M18 17.2V20M9 11H11.8M24.2 11H27M11.6 4.6L13.5 6.5M22.5 15.5L24.4 17.4M24.4 4.6L22.5 6.5M13.5 15.5L11.6 17.4"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
          />
        </svg>
      );
    case 'liquid_wave':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <line x1="1" y1="11" x2="35" y2="11" stroke="currentColor" strokeOpacity="0.22" strokeWidth="1" />
          <path
            d="M1 11L5 11L8 5L12 17L16 3.5L20 18L24 6.5L28 15L31 11L35 11"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );
    case 'orbital_rings':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <ellipse cx="18" cy="11" rx="11" ry="6.2" stroke="currentColor" strokeWidth="1.6" />
          <ellipse cx="18" cy="11" rx="10.2" ry="5.5" transform="rotate(28 18 11)" stroke="currentColor" strokeOpacity="0.55" strokeWidth="1.3" />
          <circle cx="28.5" cy="11" r="1.5" fill="currentColor" />
        </svg>
      );
    case 'nebula_particles':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          <line x1="8" y1="6" x2="17" y2="10" stroke="currentColor" strokeOpacity="0.35" strokeWidth="0.9" />
          <line x1="17" y1="10" x2="27" y2="6" stroke="currentColor" strokeOpacity="0.35" strokeWidth="0.9" />
          <circle cx="8" cy="6" r="1.8" fill="currentColor" opacity="0.8" />
          <circle cx="17" cy="10" r="2.3" fill="currentColor" />
          <circle cx="27" cy="6" r="1.7" fill="currentColor" opacity="0.85" />
          <circle cx="22" cy="16.5" r="1.8" fill="currentColor" opacity="0.9" />
        </svg>
      );
    case 'led_matrix':
      return (
        <svg viewBox="0 0 36 22" fill="none" className={className} aria-hidden="true">
          {[
            { x: 3, rows: 3 },
            { x: 9.5, rows: 5 },
            { x: 16, rows: 4 },
            { x: 22.5, rows: 5 },
            { x: 29, rows: 2 },
          ].map((col) =>
            Array.from({ length: 5 }, (_, r) => {
              const lit = r < col.rows;
              return (
                <rect
                  key={`${col.x}-${r}`}
                  x={col.x}
                  y={16.5 - r * 3.4}
                  width="4.4"
                  height="2.3"
                  rx="0.8"
                  fill="currentColor"
                  opacity={lit ? 0.55 + r * 0.11 : 0.14}
                />
              );
            }),
          )}
        </svg>
      );
    default:
      return <AudioWaveform className={className} />;
  }
}

interface VisualizerPickerProps {
  open: boolean;
  onClose: () => void;
  triggerRef?: RefObject<HTMLElement | null>;
  anchor?: 'top' | 'bottom';
  align?: 'left' | 'right';
}

export function VisualizerPicker({
  open,
  onClose,
  triggerRef,
  anchor = 'top',
  align = 'right',
}: VisualizerPickerProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const lastActiveModeRef = useRef<ActiveVisualizerMode>('aurora_silk');

  const language = useUIStore((s) => s.language);
  const {
    visualizerMode,
    visualizerSettings,
    setVisualizerMode,
    updateVisualizerSettings,
    resetVisualizerSettings,
  } = usePlayerStore();
  const t = getTranslations(language);

  if (visualizerMode !== 'off') {
    lastActiveModeRef.current = visualizerMode;
  }

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (containerRef.current?.contains(target) || triggerRef?.current?.contains(target)) {
        return;
      }
      onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      }
    };
    const timer = window.setTimeout(() => {
      document.addEventListener('mousedown', onPointerDown);
    }, 0);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [open, onClose, triggerRef]);

  const positionCls =
    anchor === 'top'
      ? align === 'right'
        ? 'bottom-full right-0 mb-3'
        : 'bottom-full left-0 mb-3'
      : align === 'right'
        ? 'top-full right-0 mt-2'
        : 'top-full left-0 mt-2';

  const isOff = visualizerMode === 'off';

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          ref={containerRef}
          initial={{ opacity: 0, y: anchor === 'top' ? 8 : -8, scale: 0.98 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: anchor === 'top' ? 6 : -6, scale: 0.98 }}
          transition={{ duration: 0.14, ease: [0.2, 0, 0, 1] }}
          className={`studio-popover absolute z-50 w-[420px] max-w-[calc(100vw-24px)] overflow-hidden rounded-xl p-4 ${positionCls}`}
        >
          {/* Header */}
          <div className="mb-3 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
            <div className="flex items-center gap-2">
              <AudioWaveform size={15} className="text-[var(--accent)]" />
              <div>
                <h3 className="text-xs font-semibold text-[var(--text-primary)]">
                  {t.player.visualizer}
                </h3>
                <p className="text-[10px] text-[var(--text-muted)]">
                  {t.player.visualizerStyles} (8)
                </p>
              </div>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                onClick={resetVisualizerSettings}
                className="studio-btn-secondary flex h-6 items-center gap-1 rounded-md px-2 text-[10px]"
                title={t.player.visualizerReset}
              >
                <RotateCcw size={10} />
                {t.player.visualizerReset}
              </button>
              <button
                onClick={() => setVisualizerMode(isOff ? lastActiveModeRef.current : 'off')}
                className={`flex h-6 items-center gap-1 rounded-md border px-2 text-[10px] font-semibold transition ${
                  isOff
                    ? 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-muted)]'
                    : 'border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]'
                }`}
              >
                <Power size={10} />
                {isOff ? t.player.visualizerTurnOff : t.player.visualizerTurnOn}
              </button>
            </div>
          </div>

          {/* 8 Styles Grid */}
          <div className="grid grid-cols-2 gap-1.5">
            {VISUALIZER_STYLES.map((style) => {
              const active = visualizerMode === style.id;
              return (
                <button
                  key={style.id}
                  onClick={() => setVisualizerMode(style.id)}
                  title={language === 'vi' ? style.descVi : style.descEn}
                  className={`group flex items-center gap-2 rounded-lg border p-2 text-left transition ${
                    active
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]'
                      : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  <div
                    className={`flex h-7 w-9 shrink-0 items-center justify-center rounded-md border ${
                      active
                        ? 'border-[var(--accent-border)] bg-[var(--bg-surface)] text-[var(--accent)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-muted)]'
                    }`}
                  >
                    <VisualizerModeIcon mode={style.id} className="h-4 w-6" />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[11px] font-medium leading-tight">
                      {language === 'vi' ? style.nameVi : style.nameEn}
                    </div>
                    <div className="mt-0.5 truncate text-[10px] text-[var(--text-muted)]">
                      {language === 'vi' ? style.tagVi : style.tagEn}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>

          {/* 6 Palettes */}
          <div className="mt-3 border-t border-[var(--border-subtle)] pt-3">
            <div className="mb-1.5 flex items-center justify-between text-[11px]">
              <span className="font-medium text-[var(--text-secondary)]">
                {t.player.visualizerPalette}
              </span>
              <span className="text-[10px] text-[var(--accent)]">
                {(() => {
                  const p = VISUALIZER_PALETTES.find(
                    (x) => x.id === visualizerSettings.colorScheme,
                  );
                  return p ? (language === 'vi' ? p.nameVi : p.nameEn) : '';
                })()}
              </span>
            </div>
            <div className="grid grid-cols-3 gap-1.5">
              {VISUALIZER_PALETTES.map((pal) => {
                const active = visualizerSettings.colorScheme === pal.id;
                return (
                  <button
                    key={pal.id}
                    onClick={() => updateVisualizerSettings({ colorScheme: pal.id })}
                    className={`flex items-center gap-1.5 rounded-lg border px-2 py-1.5 text-left text-[11px] transition ${
                      active
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] font-medium text-[var(--text-primary)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    <span
                      className="h-3 w-3 shrink-0 rounded-full ring-1 ring-black/15"
                      style={{ background: pal.previewGradient }}
                    />
                    <span className="truncate">
                      {language === 'vi' ? pal.nameVi : pal.nameEn}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Sensitivity & Smoothing */}
          <div className="mt-3 grid grid-cols-2 gap-3 border-t border-[var(--border-subtle)] pt-3">
            <div>
              <div className="mb-1 flex items-center justify-between text-[11px]">
                <span className="text-[var(--text-secondary)]">{t.player.visualizerSensitivity}</span>
                <span className="font-mono-num text-[10px] text-[var(--accent)]">
                  {Math.round(visualizerSettings.sensitivity * 100)}%
                </span>
              </div>
              <input
                type="range"
                min={0.5}
                max={2.0}
                step={0.05}
                value={visualizerSettings.sensitivity}
                onChange={(e) =>
                  updateVisualizerSettings({ sensitivity: parseFloat(e.target.value) })
                }
                className="studio-slider w-full"
              />
            </div>

            <div>
              <div className="mb-1 flex items-center justify-between text-[11px]">
                <span className="text-[var(--text-secondary)]">{t.player.visualizerSmoothing}</span>
                <span className="font-mono-num text-[10px] text-[var(--accent)]">
                  {Math.round(visualizerSettings.smoothing * 100)}%
                </span>
              </div>
              <input
                type="range"
                min={0.2}
                max={0.92}
                step={0.02}
                value={visualizerSettings.smoothing}
                onChange={(e) =>
                  updateVisualizerSettings({ smoothing: parseFloat(e.target.value) })
                }
                className="studio-slider w-full"
              />
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
