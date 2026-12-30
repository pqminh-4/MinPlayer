import type { AnalyzerFrame } from '../audioAnalyzer';
import type { ResolvedVisualizerPalette } from '../presets';

export type VisualizerVariant = 'stage' | 'split' | 'compact';

export interface VisualizerRenderContext {
  ctx: CanvasRenderingContext2D;
  width: number;
  height: number;
  dt: number;
  time: number;
  frame: AnalyzerFrame;
  palette: ResolvedVisualizerPalette;
  variant: VisualizerVariant;
  isPlaying: boolean;
  /**
   * Optional normalized radius ratio (0..0.48) of the center circular artwork disc
   * relative to Math.min(width, height). Radial renderers strictly draw OUTSIDE this radius.
   */
  innerDiscRatio?: number;
  reducedMotion?: boolean;
  isLightMode?: boolean;
}

export interface VisualizerRenderer {
  render(rc: VisualizerRenderContext): void;
  reset?(): void;
}
