import { describe, expect, it } from 'vitest';
import { inkWindow, progressAt, defaultDuration } from '../src/ink/timing';
import type { Ink } from '../src/ink/schema';

const write = (cue: number, extra: Partial<Ink> = {}): Ink =>
  ({ type: 'write', text: 'abc', cue, x: 0.1, y: 0.1, ...extra }) as Ink;

describe('cue timing (R6)', () => {
  it('starts within one frame of the cue for many fps and cue values', () => {
    for (const fps of [24, 25, 30, 50, 60]) {
      for (let cue = 0; cue <= 10; cue += 0.037) {
        const { startFrame } = inkWindow(write(cue), fps);
        expect(Math.abs(startFrame / fps - cue)).toBeLessThanOrEqual(0.5 / fps + 1e-9);
      }
    }
  });

  it('uses explicit duration when given and scales the default with text length', () => {
    expect(inkWindow(write(1, { duration: 2 }), 30).durationFrames).toBe(60);
    expect(defaultDuration(write(0, { text: 'a'.repeat(50) }))).toBeCloseTo(6);
    expect(defaultDuration(write(0))).toBe(0.5);
  });

  it('progress is clamped to [0, 1]', () => {
    const w = inkWindow(write(1, { duration: 1 }), 30);
    expect(progressAt(0, w)).toBe(0);
    expect(progressAt(30, w)).toBe(0);
    expect(progressAt(45, w)).toBeCloseTo(0.5);
    expect(progressAt(1000, w)).toBe(1);
  });
});
