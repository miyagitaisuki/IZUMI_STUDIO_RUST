import { describe, expect, it } from 'vitest';
import { resolve } from 'node:path';
import { prepareScene } from '../src/render/prepare';
import { soundEvents } from '../src/render/events';
import { yomogi } from './helpers';

const baseDir = resolve(__dirname, '../examples');
const prep = (inks: unknown[]) => prepareScene({ format: 'landscape', fps: 30, seconds: 4, inks }, { fonts: yomogi, baseDir });

describe('sound events (cho OpenCut)', () => {
  it('lists only inks with sound: true, with start time and duration in seconds', () => {
    const r = prep([
      { type: 'write', text: 'Chữ', cue: 0.5, x: 0.1, y: 0.3, duration: 1, sound: true, style: { tool: 'marker' } },
      { type: 'mark', kind: 'underline', target: { x: 0.1, y: 0.3, w: 0.3, h: 0.1 }, cue: 2 },
    ]);
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    const ev = soundEvents(r.scene);
    expect(ev).toEqual([{ index: 0, type: 'write', tool: 'marker', startSec: 0.5, durationSec: 1 }]);
  });

  it('uses the stroke count for kanji and defaults the tool to chalk', () => {
    const r = prep([{ type: 'kanji', text: '日', cue: 1, x: 0.1, y: 0.1, size: 0.2, sound: true }]);
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    const [e] = soundEvents(r.scene);
    expect(e.type).toBe('kanji');
    expect(e.tool).toBe('chalk');
    expect(e.startSec).toBeCloseTo(1);
    expect(e.durationSec).toBeCloseTo(4 * 0.35, 1); // 日 có 4 nét, mỗi nét 0.35 giây
  });

  it('returns nothing when no ink asks for sound', () => {
    const r = prep([{ type: 'write', text: 'a', cue: 0, x: 0, y: 0 }]);
    if (r.ok) expect(soundEvents(r.scene)).toEqual([]);
  });

  it('rejects a non-boolean sound flag', () => {
    const r = prep([{ type: 'write', text: 'a', cue: 0, x: 0, y: 0, sound: 'yes' }]);
    expect(r.ok).toBe(false);
  });
});
