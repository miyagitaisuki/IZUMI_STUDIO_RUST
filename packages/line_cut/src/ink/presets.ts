import type { InkPreset } from './schema';

/** Màu nét theo preset. Phấn trắng và phấn vàng. */
export const PRESET_COLORS: Record<InkPreset, string> = {
  'chalk-white': '#f2f2ec',
  'chalk-yellow': '#ffe066',
};

export const DEFAULT_PRESET: InkPreset = 'chalk-white';
