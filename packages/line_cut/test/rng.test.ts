import { describe, expect, it } from 'vitest';
import { jitterAt, mulberry32, unitAt } from '../src/ink/rng';
import { glyphProgress } from '../src/ink/progress';
import { layoutText } from '../src/ink/font';
import { yomogi } from './helpers';

describe('deterministic randomness (R5)', () => {
  it('same seed and frame give identical jitter', () => {
    for (let frame = 0; frame < 200; frame++) {
      expect(jitterAt(42, frame, 3)).toEqual(jitterAt(42, frame, 3));
    }
  });

  it('different seeds give different jitter', () => {
    expect(jitterAt(1, 10, 3)).not.toEqual(jitterAt(2, 10, 3));
  });

  it('jitter stays inside its amplitude', () => {
    for (let frame = 0; frame < 500; frame++) {
      const { dx, dy } = jitterAt(7, frame, 2);
      expect(Math.abs(dx)).toBeLessThanOrEqual(2);
      expect(Math.abs(dy)).toBeLessThanOrEqual(2);
    }
  });

  it('mulberry32 repeats for the same seed and stays in [0, 1)', () => {
    const a = mulberry32(9);
    const b = mulberry32(9);
    for (let i = 0; i < 100; i++) {
      const v = a();
      expect(v).toBe(b());
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThan(1);
    }
    expect(unitAt(3, 5)).toBe(unitAt(3, 5));
  });

  it('two layouts with the same input are identical', () => {
    const a = layoutText(yomogi, 'Nét', { x: 0, y: 0, fontSize: 60 });
    const b = layoutText(yomogi, 'Nét', { x: 0, y: 0, fontSize: 60 });
    expect(a).toEqual(b);
  });
});

describe('glyphProgress', () => {
  it('writes glyphs one after another', () => {
    expect(glyphProgress(0, 0, 3)).toBe(0);
    expect(glyphProgress(0.5, 0, 2)).toBe(1);
    expect(glyphProgress(0.5, 1, 2)).toBe(0);
    expect(glyphProgress(1, 2, 3)).toBeCloseTo(1);
  });
});
