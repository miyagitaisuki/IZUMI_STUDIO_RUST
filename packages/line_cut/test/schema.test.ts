import { describe, expect, it } from 'vitest';
import { validateInk, parseInk } from '../src/ink/schema';
import { yomogi } from './helpers';

const hasGlyph = (ch: string) => yomogi.some((f) => f.charToGlyphIndex(ch) !== 0);

describe('validateInk', () => {
  it('accepts a valid write scene', () => {
    const r = validateInk({ type: 'write', text: 'Xin chào', cue: 0.5, x: 0.1, y: 0.2, size: 0.12, style: { preset: 'chalk-yellow', jitter: 1, seed: 3 } }, { hasGlyph });
    expect(r.ok).toBe(true);
  });

  it('accepts each mark kind', () => {
    for (const kind of ['underline', 'circle', 'arrow', 'highlight']) {
      const r = validateInk({ type: 'mark', kind, target: { x: 0.1, y: 0.1, w: 0.3, h: 0.1 }, cue: 1 });
      expect(r.ok).toBe(true);
    }
  });

  it('accepts each tool and rejects unknown ones', () => {
    for (const tool of ['chalk', 'marker', 'pen']) {
      expect(validateInk({ type: 'write', text: 'a', cue: 0, x: 0, y: 0, style: { tool } }).ok).toBe(true);
    }
    expect(validateInk({ type: 'write', text: 'a', cue: 0, x: 0, y: 0, style: { tool: 'crayon' } }).ok).toBe(false);
  });

  it('reports glyphs missing from Yomogi', () => {
    const r = validateInk({ type: 'write', text: 'a😀', cue: 0, x: 0, y: 0 }, { hasGlyph });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.errors.join('\n')).toContain('thiếu glyph');
  });

  it('rejects bad fields and unknown keys', () => {
    const bad = [
      { type: 'write', text: '', cue: 0, x: 0, y: 0 },
      { type: 'write', text: 'a', cue: -1, x: 0, y: 0 },
      { type: 'write', text: 'a', cue: 0, x: 1.5, y: 0 },
      { type: 'write', text: 'a', cue: 0, x: 0, y: 0, colour: 'red' },
      { type: 'write', text: 'a', cue: 0, x: 0, y: 0, style: { preset: 'neon' } },
      { type: 'mark', kind: 'zigzag', target: { x: 0, y: 0, w: 0.1, h: 0.1 }, cue: 0 },
      { type: 'mark', kind: 'underline', target: { x: 0.9, y: 0, w: 0.3, h: 0.1 }, cue: 0 },
      { type: 'mark', kind: 'underline', target: { x: 0, y: 0, w: 0.1, h: 0.1 }, cue: 0, from: 'left' },
      { type: 'mark', kind: 'arrow', target: { x: 0, y: 0, w: 0.1, h: 0.1 }, cue: 0, from: 'up' },
      { type: 'mark', kind: 'circle', target: { x: 0, y: 0, w: 0.1, h: 0.1 }, cue: 0, color: 'red' },
      { type: 'other' },
    ];
    for (const value of bad) expect(validateInk(value).ok).toBe(false);
  });

  it('parseInk throws with Vietnamese messages', () => {
    expect(() => parseInk({ type: 'mark', kind: 'nope' })).toThrow(/ink\.kind/);
  });
});
