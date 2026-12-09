import type { ActiveVisualizerMode } from '../presets';
import type { VisualizerRenderer } from './types';
import {
  createLedMatrixRenderer,
  createMirrorPulseRenderer,
  createPrismBarsRenderer,
} from './spectrumRenderers';
import {
  createAuroraSilkRenderer,
  createLiquidWaveRenderer,
} from './waveRenderers';
import {
  createOrbitalRingsRenderer,
  createSolarHaloRenderer,
} from './radialRenderers';
import { createNebulaParticlesRenderer } from './cosmicRenderers';

export function createVisualizerRenderer(mode: ActiveVisualizerMode): VisualizerRenderer {
  switch (mode) {
    case 'prism_bars':
      return createPrismBarsRenderer();
    case 'mirror_pulse':
      return createMirrorPulseRenderer();
    case 'aurora_silk':
      return createAuroraSilkRenderer();
    case 'solar_halo':
      return createSolarHaloRenderer();
    case 'liquid_wave':
      return createLiquidWaveRenderer();
    case 'orbital_rings':
      return createOrbitalRingsRenderer();
    case 'nebula_particles':
      return createNebulaParticlesRenderer();
    case 'led_matrix':
      return createLedMatrixRenderer();
  }
}

export type { VisualizerRenderContext, VisualizerRenderer, VisualizerVariant } from './types';
