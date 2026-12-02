import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { parseStrokes, kanjivgFileName } from '../src/ink/kanjivg';
import { loadStrokes, prepareKanji } from '../src/ink/kanji-node';
import { kanjiStrokeWindow, strokeProgress, furiganaOpacity } from '../src/ink/kanji-timing';
import { validateInk } from '../src/ink/schema';
import { yomogi } from './helpers';

const strokeCountFromFile = (ch: string) =>
  (readFileSync(new URL(`../data/kanjivg/${kanjivgFileName(ch)}`, import.meta.url), 'utf8').match(/id="kvg:[0-9a-f]+-s\d+"/g) ?? []).length;

describe('KanjiVG data (R8)', () => {
  it('maps characters to KanjiVG file names', () => {
    expect(kanjivgFileName('日')).toBe('065e5.svg');
    expect(kanjivgFileName('あ')).toBe('03042.svg');
  });

  it('draws every stroke in KanjiVG order, matching the file stroke count', () => {
    for (const ch of ['日', '本', '語', 'あ', 'カ']) {
      const strokes = loadStrokes(ch);
      expect(strokes).not.toBeNull();
      expect(strokes!.length).toBe(strokeCountFromFile(ch));
    }
    expect(loadStrokes('日')!.length).toBe(4);
  });

  it('sorts strokes by their sN number even when the file lists them out of order', () => {
    const svg = '<path id="kvg:1-s2" d="B"/><path id="kvg:1-s1" d="A"/><path id="kvg:1-s10" d="C"/>';
    expect(parseStrokes(svg)).toEqual(['A', 'B', 'C']);
  });

  it('returns null when KanjiVG has no data, and prepareKanji falls back to a mask with a warning', () => {
    expect(loadStrokes('\u{9F98}')).toBeNull();
    const prep = prepareKanji('\u{9F98}', { x: 0.1, y: 0.1, size: 0.2, fonts: yomogi, width: 1920, height: 1080 });
    expect(prep.strokes).toBeNull();
    expect(prep.fallback).not.toBeNull();
    expect(prep.warnings.join('\n')).toContain('mask');
  });
});

describe('bundled lists (R2)', () => {
  for (const list of ['list-n5.txt', 'list-n4.txt', 'list-n3.txt', 'list-n2.txt', 'list-joyo.txt']) {
    it(`every character in ${list} has KanjiVG strokes`, () => {
      const chars = [...readFileSync(new URL(`../data/kanjivg/${list}`, import.meta.url), 'utf8').trim()];
      expect(chars.length).toBeGreaterThan(0);
      if (list === 'list-joyo.txt') expect(chars.length).toBe(2136);
      const missing = chars.filter((c) => !loadStrokes(c));
      expect(missing).toEqual([]);
    });
  }
});

describe('kanji timing (R8, R9)', () => {
  const ink = { type: 'kanji', text: '日', cue: 1, x: 0, y: 0 } as const;

  it('scales duration with the number of strokes', () => {
    const w4 = kanjiStrokeWindow({ ...ink }, 30, 4);
    const w12 = kanjiStrokeWindow({ ...ink }, 30, 12);
    expect(w12.durationFrames).toBeGreaterThan(w4.durationFrames);
    expect(w4.startFrame).toBe(30);
  });

  it('draws stroke i only after stroke i-1 is complete', () => {
    expect(strokeProgress(0.25, 0, 4)).toBeCloseTo(1);
    expect(strokeProgress(0.25, 1, 4)).toBeCloseTo(0);
    expect(strokeProgress(0.5, 1, 4)).toBeCloseTo(1);
    expect(strokeProgress(0.5, 2, 4)).toBeCloseTo(0);
    expect(strokeProgress(0.375, 1, 4)).toBeCloseTo(0.5);
  });

  it('furigana fades in only after the last stroke ends', () => {
    const w = kanjiStrokeWindow({ ...ink }, 30, 4);
    const end = w.startFrame + w.durationFrames;
    expect(furiganaOpacity(end, w, 15)).toBe(0);
    expect(furiganaOpacity(end + 7, w, 15)).toBeCloseTo(7 / 15);
    expect(furiganaOpacity(end + 100, w, 15)).toBe(1);
  });
});

describe('kanji schema', () => {
  it('accepts a single kanji with furigana', () => {
    expect(validateInk({ type: 'kanji', text: '日', cue: 0, x: 0.1, y: 0.1, furigana: 'ひ', style: { tool: 'marker' } }).ok).toBe(true);
  });

  it('rejects zero, two, or multiple characters', () => {
    for (const text of ['', '日本']) {
      expect(validateInk({ type: 'kanji', text, cue: 0, x: 0, y: 0 }).ok).toBe(false);
    }
  });
});
